/*
 * Start-up code and the part of libc that a small program needs, for x86-64 Linux.
 *
 * The linker uses this file instead of glibc for an executable that asks libc for nothing beyond the
 * functions below. For programs from `silk cc` it adds those in `clib.c`. Such a program has no
 * dynamic linker to run and no libc to initialize.
 * A program that needs anything else, such as threads, `fork`, sockets, or a C library, links with
 * glibc as usual. That is also why nothing here takes a lock: only one thread can exist.
 * `compiler.c` builds on this file for the compiler itself, which has threads.
 *
 * `_start`, `__silk_rt_syscall`, and the memory functions `memcpy`, `memmove`, `memset`, `memcmp`,
 * `bcmp`, `memchr` and `strlen` are in `memory.s`. After a change to either file, run `build.sh`.
 */

typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;
typedef unsigned long u64;
typedef long i64;

#define HIDDEN __attribute__((visibility("hidden")))
#define NULL ((void *)0)

HIDDEN i64 __silk_rt_syscall(i64 a, i64 b, i64 c, i64 d, i64 e, i64 f, i64 number);
void *memcpy(void *to, const void *from, u64 size);
void *memmove(void *to, const void *from, u64 size);
void *memset(void *to, int byte, u64 size);
int memcmp(const void *a, const void *b, u64 size);
u64 strlen(const char *text);
int main(int argc, char **argv, char **envp);

enum {
  SYS_read = 0, SYS_write = 1, SYS_open = 2, SYS_close = 3, SYS_stat = 4, SYS_fstat = 5, SYS_lstat = 6,
  SYS_lseek = 8, SYS_mmap = 9, SYS_mprotect = 10, SYS_munmap = 11, SYS_brk = 12, SYS_rt_sigaction = 13,
  SYS_rt_sigprocmask = 14, SYS_ioctl = 16, SYS_pread64 = 17, SYS_pwrite64 = 18, SYS_access = 21,
  SYS_sched_yield = 24, SYS_mremap = 25, SYS_madvise = 28, SYS_nanosleep = 35, SYS_getpid = 39,
  SYS_fcntl = 72, SYS_flock = 73, SYS_fsync = 74, SYS_truncate = 76, SYS_ftruncate = 77, SYS_getcwd = 79,
  SYS_chdir = 80, SYS_fchdir = 81, SYS_rename = 82,
  SYS_mkdir = 83, SYS_rmdir = 84, SYS_link = 86, SYS_unlink = 87, SYS_symlink = 88, SYS_readlink = 89,
  SYS_chmod = 90, SYS_fchmod = 91, SYS_chown = 92, SYS_fchown = 93, SYS_lchown = 94, SYS_umask = 95,
  SYS_getuid = 102, SYS_mknod = 133, SYS_arch_prctl = 158, SYS_gettid = 186, SYS_getdents64 = 217,
  SYS_clock_gettime = 228, SYS_exit_group = 231, SYS_tgkill = 234, SYS_openat = 257, SYS_mkdirat = 258,
  SYS_newfstatat = 262, SYS_unlinkat = 263, SYS_renameat = 264, SYS_linkat = 265, SYS_symlinkat = 266,
  SYS_readlinkat = 267, SYS_utimensat = 280, SYS_getrandom = 318
};

enum { ENOENT = 2, ENOMEM = 12, EACCES = 13, EEXIST = 17, ENODEV = 19, EINVAL = 22, ERANGE = 34, ENAMETOOLONG = 36, ELOOP = 40 };

/* `clib.c` replaces the first two. */
HIDDEN extern const int __silk_rt_ordinary_pages;
__attribute__((weak)) const int __silk_rt_ordinary_pages = 0;
HIDDEN void __silk_rt_exit(int status);
HIDDEN const char *__silk_rt_program = "";

/* ---- Errors ---- */

#ifndef SILK_RT_PER_THREAD
#define SILK_RT_PER_THREAD
#endif
static SILK_RT_PER_THREAD int lastError;
char **environ;

int *__errno_location(void) {
  return &lastError;
}

static i64 fail(int error) {
  lastError = error;
  return -1;
}

static i64 check(i64 result) {
  if (result < 0 && result >= -4095) { return fail((int)-result); }
  return result;
}

#define CALL0(n) check(__silk_rt_syscall(0, 0, 0, 0, 0, 0, n))
#define CALL1(n, a) check(__silk_rt_syscall((i64)(a), 0, 0, 0, 0, 0, n))
#define CALL2(n, a, b) check(__silk_rt_syscall((i64)(a), (i64)(b), 0, 0, 0, 0, n))
#define CALL3(n, a, b, c) check(__silk_rt_syscall((i64)(a), (i64)(b), (i64)(c), 0, 0, 0, n))
#define CALL4(n, a, b, c, d) check(__silk_rt_syscall((i64)(a), (i64)(b), (i64)(c), (i64)(d), 0, 0, n))

/* ---- Process ---- */

void _exit(int status) {
  for (;;) { __silk_rt_syscall(status, 0, 0, 0, 0, 0, SYS_exit_group); }
}

void abort(void) {
  /* A signal mask or an ignored SIGABRT can be inherited, so clear both. */
  const int number = 6;
  u64 mask = 1ul << (number - 1);
  u64 standard[4] = {0, 0, 0, 0};
  const i64 process = __silk_rt_syscall(0, 0, 0, 0, 0, 0, SYS_getpid);
  const i64 thread = __silk_rt_syscall(0, 0, 0, 0, 0, 0, SYS_gettid);
  __silk_rt_syscall(number, (i64)standard, 0, 8, 0, 0, SYS_rt_sigaction);
  __silk_rt_syscall(1, (i64)&mask, 0, 8, 0, 0, SYS_rt_sigprocmask);
  __silk_rt_syscall(process, thread, number, 0, 0, 0, SYS_tgkill);
  _exit(127);
}

__attribute__((weak)) void __silk_rt_exit(int status) { _exit(status); }

int getpid(void) { return (int)CALL0(SYS_getpid); }
u32 getuid(void) { return (u32)CALL0(SYS_getuid); }
int sched_yield(void) { return (int)CALL0(SYS_sched_yield); }

/* A lock of std asks for a futex through this, though only where another thread holds it. */
long syscall(long number, long a, long b, long c, long d, long e, long f) {
  return check(__silk_rt_syscall(a, b, c, d, e, f, number));
}

int nanosleep(const void *wanted, void *left) { return (int)CALL2(SYS_nanosleep, wanted, left); }

/* ---- Heap ----
 *
 * Each chunk has an 8-byte header with its size and flags, and starts 8 bytes before a multiple of
 * 16, so that the data after the header is aligned. A free chunk also stores its size in its last
 * 8 bytes, which lets the chunk after it find its start. Those bytes belong to the data of a chunk
 * in use, as in glibc.
 *
 * A small chunk that is freed goes to a list for its exact size and keeps its "used" flag, so it is
 * never merged until `flushSmall`. New small chunks are cut from `cut`, one larger chunk at a time.
 * Other free chunks are merged with free neighbours and kept in lists by size. `bits` tells which
 * lists have entries. `top` is the free end of the heap, and what is before it is always in use. It
 * has no header: that would touch a page before the program does, and the kernel can map several
 * pages at once only where none is mapped yet. The largest requests get a mapping of their own.
 */

enum {
  USED = 1,      /* the chunk is in use, or on a small list */
  BEFORE = 2,    /* the chunk before this one is in use */
  MAPPED = 4,    /* the chunk has its own mapping */
  RESTING = 8,   /* the chunk is on a small list */
  FLAGS = 15
};

#define SMALL_LIMIT 1040ul
#define LEAST 32ul
#define CUT_SIZE (16ul << 10)
#define PAGE 4096ul
#define HUGE_PAGE (2ul << 20)
#define GROWTH (64ul << 20)
/* `compiler.c` has values of its own for these. */
#ifndef ORDINARY
#define ORDINARY (4ul << 20)  /* so much of the heap comes before its first huge page */
#define FILL (256ul << 10)    /* as many bytes at most are asked for ahead of their use */
#define FILLED (8ul << 12)    /* and only by blocks up to this size */
#endif
#define MAP_LIMIT (32ul << 20)
#define LISTS 192

typedef struct Chunk {
  u64 head;
  struct Chunk *next;
  struct Chunk *back;
} Chunk;

static Chunk *small[SMALL_LIMIT / 16 + 1];
static u64 smallBytes;
static Chunk *lists[LISTS];
static u64 bits[LISTS / 64];
static Chunk *cut;
static u64 cutLeft;
static Chunk *top;
static u64 topSize;
static u8 *heapEnd;    /* the end of the main heap */
static u8 *heapFresh;  /* memory from here on has never been written */
static u64 ordinaryEnd; /* the first huge page */
static u64 filled;      /* ordinary pages up to here were asked for */

#define SIZE(c) ((c)->head & ~(u64)FLAGS)
#define AT(c, offset) ((Chunk *)((u8 *)(c) + (offset)))
#define DATA(c) ((void *)((u8 *)(c) + 8))
#define CHUNK(p) ((Chunk *)((u8 *)(p) - 8))
#define TAIL(c, size) (*(u64 *)((u8 *)(c) + (size) - 8))

static void complain(const char *text) {
  __silk_rt_syscall(2, (i64)text, (i64)strlen(text), 0, 0, 0, SYS_write);
  abort();
}

static u64 topBit(u64 value) {
  u64 bit = 0;
  if (value >> 32) { bit += 32; value >>= 32; }
  if (value >> 16) { bit += 16; value >>= 16; }
  if (value >> 8) { bit += 8; value >>= 8; }
  if (value >> 4) { bit += 4; value >>= 4; }
  if (value >> 2) { bit += 2; value >>= 2; }
  return bit + (value >> 1);
}

/* One list for each size below 1024, then eight for each power of two. */
static u64 listOf(u64 size) {
  u64 power;
  u64 index;
  if (size < 1024) { return size >> 4; }
  power = topBit(size);
  index = 64 + (power - 10) * 8 + ((size >> (power - 3)) & 7);
  return index < LISTS ? index : LISTS - 1;
}

static void enter(Chunk *c, u64 size) {
  const u64 index = listOf(size);
  Chunk *first = lists[index];
  c->next = first;
  c->back = NULL;
  if (first != NULL) { first->back = c; }
  lists[index] = c;
  bits[index >> 6] |= 1ul << (index & 63);
}

static void leave(Chunk *c, u64 size) {
  if (c->next != NULL) { c->next->back = c->back; }
  if (c->back != NULL) {
    c->back->next = c->next;
  } else {
    const u64 index = listOf(size);
    lists[index] = c->next;
    if (c->next == NULL) { bits[index >> 6] &= ~(1ul << (index & 63)); }
  }
}

/* Give back a chunk that is in no list, together with its free neighbours. */
static void release(Chunk *c, u64 size) {
  u64 before = c->head & BEFORE;
  Chunk *after = AT(c, size);
  if (size >= MAP_LIMIT && after != top) {
    /* A block that grew this large where it was. Its memory goes back as that of a mapping does. */
    const u64 from = ((u64)c + sizeof(Chunk) + PAGE - 1) & ~(PAGE - 1);
    const u64 to = ((u64)c + size - 8) & ~(PAGE - 1);
    __silk_rt_syscall((i64)from, (i64)(to - from), 4, 0, 0, 0, SYS_madvise);
  }
  if (!before) {
    const u64 length = *(u64 *)((u8 *)c - 8);
    c = AT(c, -(i64)length);
    leave(c, length);
    size += length;
    before = c->head & BEFORE;
  }
  if (after == top) {
    top = c;
    topSize += size;
    c->head = topSize | BEFORE; /* not in use, for a second `free` to notice */
    return;
  }
  if (!(after->head & USED)) {
    const u64 length = SIZE(after);
    leave(after, length);
    size += length;
    after = AT(c, size);
  }
  after->head &= ~(u64)BEFORE;
  c->head = size | before;
  TAIL(c, size) = size;
  enter(c, size);
}

static void flushSmall(void) {
  u64 i;
  for (i = 0; i <= SMALL_LIMIT / 16; i++) {
    Chunk *c = small[i];
    small[i] = NULL;
    while (c != NULL) {
      Chunk *next = c->next;
      c->head &= ~(u64)RESTING;
      release(c, SIZE(c));
      c = next;
    }
  }
  smallBytes = 0;
}

/* Ask for huge pages. They save most of the kernel's work for a page at its first touch. */
static void useHugePages(u64 from, u64 to) {
  if (from < to && !__silk_rt_ordinary_pages) { __silk_rt_syscall((i64)from, (i64)(to - from), 14, 0, 0, 0, SYS_madvise); }
}

static i64 map(u64 size) {
  return __silk_rt_syscall(0, (i64)size, 3, 0x22, -1, 0, SYS_mmap);
}

/* Make `top` larger than `size`, with about `more` bytes to spare. */
static int extendBy(u64 size, u64 more) {
  const u64 wanted = (size + 2 * LEAST + 16 + more + PAGE - 1) & ~(PAGE - 1);
  u64 at;
  u64 end;
  if (heapEnd == NULL) {
    /* The kernel maps a page for each first touch, which can cost more than the work done in the
       page. Huge pages save that, and make random access faster. But each is cleared as a whole and
       stays in memory, however little of it is used, which small programs notice more. So only a
       heap that has grown past its first 4 MiB gets them. */
    const u64 lead = ORDINARY + PAGE;
    u64 huge;
    at = (u64)__silk_rt_syscall(0, 0, 0, 0, 0, 0, SYS_brk);
    huge = (at + lead + HUGE_PAGE - 1) & ~(HUGE_PAGE - 1);
    at = huge - lead;
    end = (at + wanted + HUGE_PAGE - 1) & ~(HUGE_PAGE - 1);
    if ((u64)__silk_rt_syscall((i64)end, 0, 0, 0, 0, 0, SYS_brk) == end) {
      useHugePages(huge, end);
      heapEnd = (u8 *)end;
      heapFresh = (u8 *)at;
      ordinaryEnd = huge;
      top = (Chunk *)(at + 8);
      topSize = end - at - 16;
      return 1;
    }
  } else if ((u8 *)top + topSize + 8 == heapEnd) {
    end = ((u64)heapEnd + wanted + HUGE_PAGE - 1) & ~(HUGE_PAGE - 1);
    if ((u64)__silk_rt_syscall((i64)end, 0, 0, 0, 0, 0, SYS_brk) == end) {
      useHugePages((u64)heapEnd > ordinaryEnd ? (u64)heapEnd : ordinaryEnd, end);
      topSize += end - (u64)heapEnd;
      heapEnd = (u8 *)end;
      return 1;
    }
  }
  /* The heap cannot grow where it is. Continue in a new mapping, and close the old end with a chunk
     that always counts as used. */
  at = (u64)map(wanted);
  if (at >= (u64)-4095) { return 0; }
  if (top != NULL) {
    Chunk *old = top;
    const u64 rest = topSize - LEAST;
    Chunk *fence = AT(old, rest);
    top = NULL;
    fence->head = LEAST | USED | BEFORE;
    if (rest >= LEAST) {
      old->head = rest | USED | BEFORE;
      release(old, rest);
    }
  }
  if (heapEnd == NULL) { heapEnd = (u8 *)1; }
  heapFresh = (u8 *)at;
  top = (Chunk *)(at + 8);
  topSize = wanted - 16;
  return 1;
}

/* Take less when the process may not have a full step more. */
static int extend(u64 size) {
  return extendBy(size, GROWTH) || extendBy(size, 1ul << 20) || extendBy(size, 0);
}

/* A chunk of `size` bytes from the end of the heap. `top` always keeps room for a closing chunk. */
static Chunk *fromTop(u64 size) {
  Chunk *c;
  if (topSize < size + 2 * LEAST && !extend(size)) { return NULL; }
  c = top;
  top = AT(c, size);
  topSize -= size;
  c->head = size | USED | BEFORE;
  if ((u8 *)top > heapFresh) { heapFresh = (u8 *)top; }
  return c;
}

/* The same for a chunk that is soon written as a whole. Before the huge pages, ask for the pages of
   several such chunks at once, which costs much less than a fault for each: as many as the heap has
   already, up to a limit. Old kernels refuse, and then the pages come with the faults. */
static Chunk *filledFromTop(u64 size) {
  const u64 at = (u64)top;
  const u64 limit = (u64)heapEnd < ordinaryEnd ? (u64)heapEnd : ordinaryEnd;
  if (at + size > filled && at + size < limit) {
    const u64 from = (at > filled ? at : filled) & ~(PAGE - 1);
    const u64 used = at + size - (ordinaryEnd - ORDINARY - PAGE);
    const u64 to = (at + size + (used < FILL ? used : FILL) + PAGE - 1) & ~(PAGE - 1);
    filled = to < limit ? to : limit;
    __silk_rt_syscall((i64)from, (i64)(filled - from), 23, 0, 0, 0, SYS_madvise);
  }
  return fromTop(size);
}

/* The same for a large block. A loop that reads one array and writes another is slow when both are at
   about the same place in their pages: the processor compares only those bits of the addresses at
   first, and takes a load for one of the bytes just stored. So let each block start a quarter of a
   page further into its page than the one before. */
static Chunk *shadedFromTop(u64 size) {
  static u64 shade;
  static u64 tail;
  const int isLong = size >= HUGE_PAGE;
  u64 gap;
  Chunk *before;
  Chunk *c;
  if (topSize < size + 2 * PAGE + 2 * LEAST && !extend(size + 2 * PAGE)) { return fromTop(size); }
  /* What comes after a long block often needs little. In huge pages it would take all of the one where
     the block ends, or of the next. So those two are only huge if more such blocks follow. */
  if (isLong && tail != 0) {
    useHugePages(tail, tail + 2 * HUGE_PAGE);
    tail = 0;
  }
  gap = (shade - (u64)DATA(top)) & (PAGE - 1);
  shade += PAGE / 4;
  if (gap == 0) {
    c = fromTop(size);
  } else {
    if (gap < LEAST) { gap += PAGE; }
    before = fromTop(gap);
    c = fromTop(size);
    release(before, gap);
  }
  if (isLong && (u64)top >= ordinaryEnd && (u64)top + 2 * HUGE_PAGE <= (u64)heapEnd) {
    tail = (u64)top & ~(HUGE_PAGE - 1);
    __silk_rt_syscall((i64)tail, 2 * HUGE_PAGE, 15, 0, 0, 0, SYS_madvise);
  }
  return c;
}

/* Keep the first `size` bytes of a chunk in use, and give back the rest if it can be a chunk. */
static void split(Chunk *c, u64 have, u64 size) {
  if (have - size >= LEAST) {
    Chunk *rest = AT(c, size);
    c->head = size | (c->head & FLAGS);
    rest->head = (have - size) | USED | BEFORE;
    release(rest, have - size);
  }
}

static Chunk *fromLists(u64 size) {
  u64 index = listOf(size);
  u64 word;
  u64 set;
  Chunk *c;
  if (index >= 64) {
    /* Chunks in the first list can still be too small. Look at a few. */
    u64 tries = index == LISTS - 1 ? ~0ul : 8;
    for (c = lists[index]; c != NULL && tries != 0; c = c->next, tries--) {
      if (SIZE(c) >= size) { goto found; }
    }
    index++;
    if (index >= LISTS) { return NULL; }
  }
  word = index >> 6;
  set = bits[word] & (~0ul << (index & 63));
  while (set == 0) {
    word++;
    if (word == LISTS / 64) { return NULL; }
    set = bits[word];
  }
  c = lists[(word << 6) + topBit(set & (0 - set))];
found: {
    const u64 have = SIZE(c);
    leave(c, have);
    c->head |= USED;
    AT(c, have)->head |= BEFORE;
    split(c, have, size);
    return c;
  }
}

static void *fromMapping(u64 size, int isFull) {
  /* `size` includes the header. The data starts 16 bytes into the mapping. */
  const u64 length = (size + 8 + PAGE - 1) & ~(PAGE - 1);
  const i64 at = map(length);
  Chunk *c;
  if (at < 0 && at >= -4095) { return NULL; }
  /* Not for a new block: a program may use little of one, such as of a sparse table. */
  if (isFull) { useHugePages((u64)at, (u64)at + length); }
  c = (Chunk *)(at + 8);
  *(u64 *)at = 0;
  c->head = (length - 16) | USED | MAPPED;
  return DATA(c);
}

static void *largeChunk(u64 size) {
  Chunk *c;
  if (size >= MAP_LIMIT) { return fromMapping(size, 0); }
  c = fromLists(size);
  if (c == NULL && smallBytes > (1ul << 20) && topSize < size + 2 * LEAST) {
    flushSmall();
    c = fromLists(size);
  }
  if (c == NULL) {
    /* A program may use little of a larger buffer. */
    c = size <= FILLED ? filledFromTop(size) : size < 32 * PAGE ? fromTop(size) : shadedFromTop(size);
  }
  return c != NULL ? DATA(c) : NULL;
}

/* The largest free chunk that has more than `size` bytes but is too small for `fromLists` to find
   when it looks for a full cut. */
static Chunk *fromPieces(u64 size) {
  const u64 from = listOf(size) + 1;
  u64 word = listOf(CUT_SIZE) >> 6;
  u64 set = bits[word] & ((1ul << (listOf(CUT_SIZE) & 63)) - 1);
  Chunk *c;
  u64 index;
  while (set == 0) {
    if (word == 0) { return NULL; }
    word--;
    set = bits[word];
  }
  index = (word << 6) + topBit(set);
  if (index < from) { return NULL; }
  c = lists[index];
  leave(c, SIZE(c));
  c->head |= USED;
  AT(c, SIZE(c))->head |= BEFORE;
  return c;
}

/* A chunk to cut small chunks from, or one of just `size` bytes. Free memory comes first, since a
   program can otherwise keep growing while it moves from blocks of one size to another. */
static Chunk *toCut(u64 size) {
  Chunk *c = fromLists(CUT_SIZE);
  if (c == NULL) { c = fromPieces(size + LEAST); }
  if (c == NULL && smallBytes > (1ul << 20) && topSize < CUT_SIZE + 2 * LEAST) {
    flushSmall();
    c = fromLists(CUT_SIZE);
    if (c == NULL) { c = fromPieces(size + LEAST); }
  }
  if (c == NULL) { c = fromLists(size); }
  return c != NULL ? c : filledFromTop(CUT_SIZE);
}

static void *smallChunk(u64 size) {
  Chunk *c;
  if (cutLeft < size + LEAST) {
    c = toCut(size);
    if (c == NULL) { return NULL; }
    if (SIZE(c) < size + LEAST) { return DATA(c); }
    if (cutLeft != 0) {
      /* The rest is always a whole chunk. */
      cut->head |= USED;
      release(cut, cutLeft);
    }
    cut = c;
    cutLeft = SIZE(cut);
  }
  c = cut;
  cut = AT(c, size);
  cutLeft -= size;
  cut->head = cutLeft | USED | BEFORE;
  c->head = size | USED | (c->head & BEFORE);
  return DATA(c);
}

static u64 chunkSize(u64 size) {
  const u64 rounded = (size + 8 + 15) & ~15ul;
  return rounded < LEAST ? LEAST : rounded;
}

void *malloc(u64 size) {
  void *data;
  if (size <= SMALL_LIMIT - 8) {
    const u64 length = chunkSize(size);
    Chunk *c = small[length >> 4];
    if (c != NULL) {
      small[length >> 4] = c->next;
      smallBytes -= length;
      c->head &= ~(u64)RESTING;
      return DATA(c);
    }
    data = smallChunk(length);
  } else {
    data = size < (1ul << 47) ? largeChunk(chunkSize(size)) : NULL;
  }
  if (data == NULL) { lastError = ENOMEM; }
  return data;
}

static void trim(void) {
  /* Keep one step of growth, and return the rest once it is at least as large. */
  const u64 end = ((u64)top + GROWTH + HUGE_PAGE - 1) & ~(HUGE_PAGE - 1);
  if ((u8 *)top + topSize + 8 == heapEnd && end < (u64)heapEnd
      && (u64)__silk_rt_syscall((i64)end, 0, 0, 0, 0, 0, SYS_brk) == end) {
    topSize -= (u64)heapEnd - end;
    heapEnd = (u8 *)end;
    if (heapFresh > heapEnd) { heapFresh = heapEnd; }
  }
}

void free(void *data) {
  Chunk *c;
  u64 head;
  u64 size;
  if (data == NULL) { return; }
  c = CHUNK(data);
  head = c->head;
  size = head & ~(u64)FLAGS;
  if ((head & (USED | RESTING)) != USED || ((u64)data & 15) != 0) { complain("free(): invalid pointer\n"); }
  if (head & MAPPED) {
    const u64 at = ((u64)c - 8) & ~(PAGE - 1);
    const int error = lastError;
    __silk_rt_syscall((i64)at, (i64)((u64)c + 8 + size - at), 0, 0, 0, 0, SYS_munmap);
    lastError = error;
    return;
  }
  if (size <= SMALL_LIMIT) {
    c->head = head | RESTING;
    c->next = small[size >> 4];
    small[size >> 4] = c;
    smallBytes += size;
    return;
  }
  release(c, size);
  if (topSize > 2 * GROWTH) { trim(); }
}

void *calloc(u64 count, u64 size) {
  u64 bytes;
  void *data;
  u8 *fresh;
  Chunk *c;
  if (__builtin_mul_overflow(count, size, &bytes)) {
    lastError = ENOMEM;
    return NULL;
  }
  fresh = heapFresh;
  data = malloc(bytes);
  if (data == NULL) { return NULL; }
  c = CHUNK(data);
  if (c->head & MAPPED) { return data; }
  /* Memory taken from the untouched end of the heap is zero already. */
  if (fresh != NULL && heapFresh != fresh && (u8 *)data + bytes > fresh && (u8 *)data < fresh + CUT_SIZE
      && AT(c, SIZE(c)) == top) {
    const u64 used = (u8 *)data < fresh ? (u64)(fresh - (u8 *)data) : 0;
    memset(data, 0, used < bytes ? used : bytes);
    return data;
  }
  return memset(data, 0, bytes);
}

void *realloc(void *data, u64 wanted) {
  Chunk *c;
  Chunk *after;
  u64 have;
  u64 size;
  void *moved;
  if (data == NULL) { return malloc(wanted); }
  if (wanted == 0) {
    free(data);
    return NULL;
  }
  if (wanted >= (1ul << 47)) {
    lastError = ENOMEM;
    return NULL;
  }
  c = CHUNK(data);
  if ((c->head & (USED | RESTING)) != USED) { complain("realloc(): invalid pointer\n"); }
  have = SIZE(c);
  size = chunkSize(wanted);
  if (c->head & MAPPED) {
    const u64 at = ((u64)c - 8) & ~(PAGE - 1);
    const u64 lead = (u64)c - at;
    const u64 length = (lead + size + PAGE - 1) & ~(PAGE - 1);
    if (size >= MAP_LIMIT / 2) {
      const i64 to = __silk_rt_syscall((i64)at, (i64)(lead + 8 + have), (i64)length, 1, 0, 0, SYS_mremap);
      if (to < 0 && to >= -4095) {
        lastError = ENOMEM;
        return NULL;
      }
      c = (Chunk *)((u64)to + lead);
      c->head = (length - lead - 8) | USED | MAPPED;
      return DATA(c);
    }
  } else if (have <= SMALL_LIMIT) {
    /* A small chunk goes back to the list for its size, so it cannot change size. */
    if (size == have) { return data; }
  } else {
    if (size <= have) {
      if (size > SMALL_LIMIT) {
        split(c, have, size);
        return data;
      }
    } else {
      after = AT(c, have);
      if (after == top) {
        if (topSize >= size - have + 2 * LEAST || (extend(size - have) && after == top)) {
          topSize -= size - have;
          top = AT(c, size);
          c->head = size | (c->head & FLAGS);
          if ((u8 *)top > heapFresh) { heapFresh = (u8 *)top; }
          return data;
        }
      } else if (!(after->head & USED) && have + SIZE(after) >= size) {
        const u64 more = SIZE(after);
        leave(after, more);
        AT(after, more)->head |= BEFORE;
        c->head = (have + more) | (c->head & FLAGS);
        split(c, have + more, size);
        return data;
      }
    }
  }
  if (size >= MAP_LIMIT && have > size / 4) {
    moved = fromMapping(size, 1);
    if (moved == NULL) { lastError = ENOMEM; }
  } else {
    moved = malloc(wanted);
  }
  if (moved == NULL) { return NULL; }
  have -= 8;
  memcpy(moved, data, have < wanted ? have : wanted);
  free(data);
  return moved;
}

static void *aligned(u64 alignment, u64 size) {
  u8 *data;
  u8 *at;
  Chunk *c;
  u64 have;
  if (alignment <= 16) { return malloc(size); }
  if (size >= (1ul << 47) || alignment >= (1ul << 47)) { return NULL; }
  /* A chunk that must be cut to size cannot come from the small lists. */
  have = chunkSize(size) + alignment + LEAST;
  data = largeChunk(have <= SMALL_LIMIT ? SMALL_LIMIT + 16 : have);
  if (data == NULL) { return NULL; }
  c = CHUNK(data);
  have = SIZE(c);
  at = (u8 *)(((u64)data + alignment - 1) & ~(alignment - 1));
  if (c->head & MAPPED) {
    /* Leave out whole pages before the data. `free` finds the first page from the header. */
    if (at != data) {
      const u64 start = (u64)c - 8;
      const u64 kept = ((u64)at - 16) & ~(PAGE - 1);
      if (kept != start) { __silk_rt_syscall((i64)start, (i64)(kept - start), 0, 0, 0, 0, SYS_munmap); }
      CHUNK(at)->head = (have - (u64)(at - data)) | USED | MAPPED;
    }
    return at;
  }
  if (at != data) {
    u64 lead;
    if ((u64)(at - data) < LEAST) { at += alignment; }
    lead = (u64)(at - data);
    CHUNK(at)->head = (have - lead) | USED;
    c->head = lead | USED | (c->head & BEFORE);
    release(c, lead);
    c = CHUNK(at);
    have -= lead;
  }
  split(c, have, chunkSize(size));
  return at;
}

void *aligned_alloc(u64 alignment, u64 size) {
  void *data;
  if (alignment == 0 || (alignment & (alignment - 1)) != 0) {
    lastError = EINVAL;
    return NULL;
  }
  data = aligned(alignment, size);
  if (data == NULL) { lastError = ENOMEM; }
  return data;
}

int posix_memalign(void **out, u64 alignment, u64 size) {
  void *data;
  const int error = lastError;
  if (alignment < 8 || (alignment & (alignment - 1)) != 0) { return EINVAL; }
  data = aligned(alignment, size);
  lastError = error;
  if (data == NULL) { return ENOMEM; }
  *out = data;
  return 0;
}

#ifdef SILK_RT_AFTER_HEAP
#include SILK_RT_AFTER_HEAP
#endif

/* The heap above is set up by its first use, so there is nothing to tune. */
int mallopt(int option, int value) {
  (void)option;
  (void)value;
  return 0;
}

/* Tells where the heap ends. What `malloc` gives beyond that lies in a mapping. */
void *sbrk(i64 change) { return change == 0 ? heapEnd : (void *)fail(ENOMEM); }

void *mmap(void *at, u64 size, int protection, int flags, int fd, i64 offset) {
  return (void *)check(__silk_rt_syscall((i64)at, (i64)size, protection, flags, fd, offset, SYS_mmap));
}

int munmap(void *at, u64 size) { return (int)CALL2(SYS_munmap, at, size); }
int mprotect(void *at, u64 size, int protection) { return (int)CALL3(SYS_mprotect, at, size, protection); }
int madvise(void *at, u64 size, int advice) { return (int)CALL3(SYS_madvise, at, size, advice); }

/* ---- Files ---- */

i64 read(int fd, void *data, u64 size) { return CALL3(SYS_read, fd, data, size); }
i64 write(int fd, const void *data, u64 size) { return CALL3(SYS_write, fd, data, size); }
i64 pread(int fd, void *data, u64 size, i64 at) { return CALL4(SYS_pread64, fd, data, size, at); }
i64 pwrite(int fd, const void *data, u64 size, i64 at) { return CALL4(SYS_pwrite64, fd, data, size, at); }
i64 lseek(int fd, i64 offset, int from) { return CALL3(SYS_lseek, fd, offset, from); }
int close(int fd) { return (int)CALL1(SYS_close, fd); }
int fsync(int fd) { return (int)CALL1(SYS_fsync, fd); }
int flock(int fd, int operation) { return (int)CALL2(SYS_flock, fd, operation); }
int truncate(const char *path, i64 size) { return (int)CALL2(SYS_truncate, path, size); }
int ftruncate(int fd, i64 size) { return (int)CALL2(SYS_ftruncate, fd, size); }
int access(const char *path, int mode) { return (int)CALL2(SYS_access, path, mode); }
int chmod(const char *path, u32 mode) { return (int)CALL2(SYS_chmod, path, mode); }
int mkdir(const char *path, u32 mode) { return (int)CALL2(SYS_mkdir, path, mode); }
int rmdir(const char *path) { return (int)CALL1(SYS_rmdir, path); }
int rename(const char *from, const char *to) { return (int)CALL2(SYS_rename, from, to); }
int symlink(const char *target, const char *path) { return (int)CALL2(SYS_symlink, target, path); }
i64 readlink(const char *path, char *data, u64 size) { return CALL3(SYS_readlink, path, data, size); }
int link(const char *from, const char *to) { return (int)CALL2(SYS_link, from, to); }
int unlink(const char *path) { return (int)CALL1(SYS_unlink, path); }
int fchmod(int fd, u32 mode) { return (int)CALL2(SYS_fchmod, fd, mode); }
int chown(const char *path, u32 user, u32 group) { return (int)CALL3(SYS_chown, path, user, group); }
int fchown(int fd, u32 user, u32 group) { return (int)CALL3(SYS_fchown, fd, user, group); }
int lchown(const char *path, u32 user, u32 group) { return (int)CALL3(SYS_lchown, path, user, group); }
u32 umask(u32 mode) { return (u32)CALL1(SYS_umask, mode); }
int mkfifo(const char *path, u32 mode) { return (int)CALL3(SYS_mknod, path, mode | 0010000, 0); }
int chdir(const char *path) { return (int)CALL1(SYS_chdir, path); }
int fchdir(int fd) { return (int)CALL1(SYS_fchdir, fd); }
int mkdirat(int dir, const char *path, u32 mode) { return (int)CALL3(SYS_mkdirat, dir, path, mode); }
int unlinkat(int dir, const char *path, int flags) { return (int)CALL3(SYS_unlinkat, dir, path, flags); }

int renameat(int fromDir, const char *from, int toDir, const char *to) {
  return (int)CALL4(SYS_renameat, fromDir, from, toDir, to);
}

int linkat(int fromDir, const char *from, int toDir, const char *to, int flags) {
  return (int)check(__silk_rt_syscall(fromDir, (i64)from, toDir, (i64)to, flags, 0, SYS_linkat));
}

int symlinkat(const char *target, int dir, const char *path) {
  return (int)CALL3(SYS_symlinkat, target, dir, path);
}

i64 readlinkat(int dir, const char *path, char *data, u64 size) {
  return CALL4(SYS_readlinkat, dir, path, data, size);
}

/* The kernel would take no path as `dir` itself, which only `futimens` offers. */
int utimensat(int dir, const char *path, const void *times, int flags) {
  if (path == NULL) { return (int)fail(EINVAL); }
  return (int)CALL4(SYS_utimensat, dir, path, times, flags);
}

int futimens(int fd, const void *times) {
  return (int)check(__silk_rt_syscall(fd, 0, (i64)times, 0, 0, 0, SYS_utimensat));
}

/* These two take their last argument in the same register as a variadic function would. */
int open(const char *path, int flags, u32 mode) { return (int)CALL3(SYS_open, path, flags, mode); }
int fcntl(int fd, int command, i64 argument) { return (int)CALL3(SYS_fcntl, fd, command, argument); }

/* The kernel and glibc agree on the layout of `struct stat`. The linker supplies `stat` and the other
   names that glibc only has in this form. */
int __xstat(int version, const char *path, void *out) {
  (void)version;
  return (int)CALL2(SYS_stat, path, out);
}

int __lxstat(int version, const char *path, void *out) {
  (void)version;
  return (int)CALL2(SYS_lstat, path, out);
}

int __fxstat(int version, int fd, void *out) {
  (void)version;
  return (int)CALL2(SYS_fstat, fd, out);
}

int isatty(int fd) {
  u8 settings[64];
  return CALL3(SYS_ioctl, fd, 0x5401, settings) == 0;
}

typedef struct Dir {
  int fd;
  int at;
  int end;
  int unused;
  u8 data[32768];
} Dir;

Dir *opendir(const char *path) {
  /* read only, directory, close on exec */
  const int fd = open(path, 0200000 | 02000000, 0);
  Dir *dir;
  if (fd < 0) { return NULL; }
  dir = malloc(sizeof(Dir));
  if (dir == NULL) {
    close(fd);
    lastError = ENOMEM;
    return NULL;
  }
  dir->fd = fd;
  dir->at = 0;
  dir->end = 0;
  return dir;
}

/* An entry has the same layout from the kernel as in glibc's `struct dirent`. */
void *readdir(Dir *dir) {
  u8 *entry;
  if (dir->at >= dir->end) {
    const i64 count = __silk_rt_syscall(dir->fd, (i64)dir->data, sizeof(dir->data), 0, 0, 0, SYS_getdents64);
    if (count <= 0) {
      /* A directory that was removed while open has no more entries. */
      if (count < 0 && count != -ENOENT) { lastError = (int)-count; }
      return NULL;
    }
    dir->at = 0;
    dir->end = (int)count;
  }
  entry = dir->data + dir->at;
  dir->at += *(u16 *)(entry + 16);
  return entry;
}

int closedir(Dir *dir) {
  const int fd = dir->fd;
  free(dir);
  return close(fd);
}

typedef struct Stat {
  u64 device;
  u64 file;
  u64 links;
  u32 mode;
  u32 owners[3];
  u64 special;
  u32 rest[24];
} Stat;

static int isTerminalAt(const char *path, const Stat *terminal) {
  Stat each;
  return __silk_rt_syscall((i64)path, (i64)&each, 0, 0, 0, 0, SYS_stat) >= 0 && (each.mode & 0170000) == 0020000
    && each.device == terminal->device && each.file == terminal->file && each.special == terminal->special;
}

/* The name of terminal `fd`, which the kernel knows. It can be a name from another mount namespace;
   then the terminal may still be in one of the usual places. */
char *ttyname(int fd) {
  static char name[4096];
  static const char *const places[] = { "/dev/pts/", "/dev/" };
  char link[32] = "/proc/self/fd/";
  char digits[12];
  Stat terminal;
  u64 at = 14;
  u64 count = 0;
  u64 i;
  i64 size;
  int number = fd;
  if (!isatty(fd) || CALL2(SYS_fstat, fd, &terminal) < 0) { return NULL; }
  do {
    digits[count++] = (char)('0' + number % 10);
    number /= 10;
  } while (number != 0);
  while (count != 0) { link[at++] = digits[--count]; }
  link[at] = 0;
  size = __silk_rt_syscall((i64)link, (i64)name, sizeof(name) - 1, 0, 0, 0, SYS_readlink);
  if (size > 0) {
    name[size] = 0;
    if (name[0] == '/' && isTerminalAt(name, &terminal)) { return name; }
  }
  for (i = 0; i < 2; i++) {
    const u64 start = strlen(places[i]);
    const int error = lastError;
    Dir *dir = opendir(places[i]);
    u8 *entry;
    int isFound = 0;
    lastError = error;
    if (dir == NULL) { continue; }
    memcpy(name, places[i], start);
    while (!isFound && (entry = readdir(dir)) != NULL) {
      memcpy(name + start, entry + 19, strlen((const char *)entry + 19) + 1);
      isFound = isTerminalAt(name, &terminal);
    }
    closedir(dir);
    if (isFound) { return name; }
  }
  lastError = ENODEV;
  return NULL;
}

/* The kernel cannot give a path of 4096 bytes or more. Find the name of each directory in the one
   above it, from the current directory up to the root. Returns the start of the path, which ends at
   the end of `*block`. */
static char *longDirectory(char **block) {
  Stat root;
  Stat here;
  u64 room = 16384;
  char *path = malloc(room);
  u64 at = room - 1;
  int fd = (int)check(__silk_rt_syscall((i64)".", 010000000 | 0200000 | 02000000, 0, 0, 0, 0, SYS_open));
  *block = NULL;
  if (path == NULL || fd < 0 || CALL2(SYS_stat, "/", &root) < 0 || CALL2(SYS_fstat, fd, &here) < 0) { goto bad; }
  path[at] = 0;
  while (here.device != root.device || here.file != root.file) {
    Stat above;
    Dir *dir;
    u8 *entry;
    u64 length = 0;
    const int up = (int)CALL4(SYS_openat, fd, "..", 0200000 | 02000000, 0);
    if (up < 0) { goto bad; }
    close(fd);
    fd = up;
    if (CALL2(SYS_fstat, fd, &above) < 0) { goto bad; }
    dir = malloc(sizeof(Dir));
    if (dir == NULL) { goto bad; }
    dir->fd = fd;
    dir->at = 0;
    dir->end = 0;
    lastError = ENOENT;
    while ((entry = readdir(dir)) != NULL) {
      const char *name = (const char *)entry + 19;
      Stat each;
      if (name[0] == '.' && (name[1] == 0 || (name[1] == '.' && name[2] == 0))) { continue; }
      /* The number in the entry can be another one, as for a directory with a mount on it. */
      if (__silk_rt_syscall(fd, (i64)name, (i64)&each, 0x100, 0, 0, SYS_newfstatat) < 0) { continue; }
      if (each.device != here.device || each.file != here.file) { continue; }
      length = strlen(name);
      if (at < length + 1) {
        const u64 used = room - at;
        char *larger = malloc(room * 2);
        if (larger == NULL) {
          length = 0;
          break;
        }
        memcpy(larger + room * 2 - used, path + at, used);
        free(path);
        path = larger;
        room *= 2;
        at = room - used;
      }
      at -= length + 1;
      path[at] = '/';
      memcpy(path + at + 1, name, length);
      break;
    }
    free(dir);
    if (length == 0) { goto bad; }
    here = above;
  }
  close(fd);
  *block = path;
  return path + at;
bad: {
    const int error = lastError;
    if (fd >= 0) { close(fd); }
    free(path);
    lastError = error;
    return NULL;
  }
}

char *getcwd(char *out, u64 size) {
  char path[4096];
  char *block = NULL;
  const char *from = path;
  char *to = out;
  i64 length;
  if (out != NULL && size == 0) {
    lastError = EINVAL;
    return NULL;
  }
  length = __silk_rt_syscall((i64)path, sizeof(path), 0, 0, 0, 0, SYS_getcwd);
  if (length == -ENAMETOOLONG) {
    from = longDirectory(&block);
    if (from == NULL) { return NULL; }
    length = (i64)strlen(from) + 1;
  }
  if (length < 0) {
    lastError = (int)-length;
    return NULL;
  }
  if (from[0] != '/') { /* the directory is outside the root of this process */
    lastError = ENOENT;
    return NULL;
  }
  if (size != 0 && size < (u64)length) {
    lastError = ERANGE;
    to = NULL;
  } else {
    if (to == NULL) { to = malloc(size != 0 ? size : (u64)length); }
    if (to != NULL) { memcpy(to, from, (u64)length); }
  }
  free(block);
  return to;
}

char *mkdtemp(char *pattern) {
  static const char letters[] = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
  const u64 length = strlen(pattern);
  int tries;
  if (length < 6 || memcmp(pattern + length - 6, "XXXXXX", 6) != 0) {
    lastError = EINVAL;
    return NULL;
  }
  for (tries = 0; tries < 1000; tries++) {
    u8 random[6];
    i64 result;
    int i;
    if (CALL3(SYS_getrandom, random, 6, 0) != 6) { break; }
    for (i = 0; i < 6; i++) { pattern[length - 6 + (u64)i] = letters[random[i] % 62]; }
    result = __silk_rt_syscall((i64)pattern, 0700, 0, 0, 0, 0, SYS_mkdir);
    if (result == 0) { return pattern; }
    if (result != -EEXIST) {
      lastError = (int)-result;
      break;
    }
    lastError = EEXIST;
  }
  memcpy(pattern + length - 6, "XXXXXX", 6);
  return NULL;
}

/* Whether what follows a name asks for a directory: a last slash, `/.` at the end, or `/..`. */
static int needsDirectory(const char *text) {
  while (*text == '/') {
    while (*text == '/') { text++; }
    if (*text == 0) { return 1; }
    if (*text != '.') { return 0; }
    text++;
    if (*text == 0 || (*text == '.' && (text[1] == 0 || text[1] == '/'))) { return 1; }
  }
  return 0;
}

char *realpath(const char *path, char *out) {
  char target[4096];
  char *rest = NULL; /* what is still to be resolved */
  char *done = NULL; /* the resolved start, in a block of `room` bytes */
  char *result = NULL;
  u64 room = 4096;
  u64 at = 0;
  u64 size = 0;
  int links = 0;
  if (path == NULL || path[0] == 0) {
    lastError = path == NULL ? EINVAL : ENOENT;
    return NULL;
  }
  rest = malloc(strlen(path) + 1);
  if (rest == NULL) { return NULL; }
  memcpy(rest, path, strlen(path) + 1);
  if (path[0] != '/') {
    char *here = getcwd(NULL, 0);
    if (here == NULL) { goto end; }
    size = strlen(here);
    room += size;
    done = malloc(room);
    if (done != NULL) { memcpy(done, here, size); }
    free(here);
    if (size == 1) { size = 0; }
  } else {
    done = malloc(room);
  }
  if (done == NULL) { goto end; }
  while (rest[at] != 0) {
    const u64 before = size;
    u64 start;
    u64 count;
    i64 linked;
    while (rest[at] == '/') { at++; }
    start = at;
    while (rest[at] != 0 && rest[at] != '/') { at++; }
    count = at - start;
    if (count == 0 || (count == 1 && rest[start] == '.')) { continue; }
    if (count == 2 && rest[start] == '.' && rest[start + 1] == '.') {
      while (size != 0 && done[size - 1] != '/') { size--; }
      if (size != 0) { size--; }
      continue;
    }
    if (size + count + 8 > room) {
      char *larger;
      room = 2 * (size + count + 8);
      larger = realloc(done, room);
      if (larger == NULL) { goto end; }
      done = larger;
    }
    done[size] = '/';
    memcpy(done + size + 1, rest + start, count);
    size += 1 + count;
    done[size] = 0;
    linked = __silk_rt_syscall((i64)done, (i64)target, sizeof(target), 0, 0, 0, SYS_readlink);
    if (linked == -EINVAL) { /* it exists, and is no link */
      if (needsDirectory(rest + at)) {
        Stat found;
        memcpy(done + size, "/", 2);
        if (CALL2(SYS_stat, done, &found) < 0) { goto end; }
      }
      continue;
    }
    if (linked < 0) {
      lastError = (int)-linked;
      /* As in glibc, the caller can see which part of the path it is. */
      if (out != NULL && (linked == -ENOENT || linked == -EACCES) && size < 4096) { memcpy(out, done, size + 1); }
      goto end;
    }
    links++;
    if (links > 40) {
      lastError = ELOOP;
      goto end;
    }
    {
      const u64 left = strlen(rest + at) + 1;
      char *joined = malloc((u64)linked + left);
      if (joined == NULL) { goto end; }
      memcpy(joined, target, (u64)linked);
      memcpy(joined + linked, rest + at, left);
      free(rest);
      rest = joined;
      at = 0;
    }
    size = target[0] == '/' ? 0 : before;
  }
  if (size == 0) { done[size++] = '/'; }
  done[size] = 0;
  if (out != NULL && size >= 4096) {
    lastError = ENAMETOOLONG;
    goto end;
  }
  result = out != NULL ? out : malloc(size + 1);
  if (result != NULL) { memcpy(result, done, size + 1); }
end: {
    const int error = lastError;
    free(rest);
    free(done);
    lastError = error;
    return result;
  }
}

/* ---- Environment ---- */

static char **ownEnvironment; /* the copy that `setenv` made, if any */

static char **findVariable(const char *name, u64 length) {
  char **entry = environ;
  if (entry == NULL || length == 0) { return NULL; }
  for (; *entry != NULL; entry++) {
    const char *text = *entry;
    u64 i = 0;
    while (i < length && text[i] == name[i]) { i++; }
    if (i == length && text[i] == '=') { return entry; }
  }
  return NULL;
}

char *getenv(const char *name) {
  const u64 length = strlen(name);
  char **entry = findVariable(name, length);
  return entry != NULL ? *entry + length + 1 : NULL;
}

/* A string that `setenv` made. `getenv` results can stay in use, so it is never freed, but it is used
   again when the same variable gets the same value. */
typedef struct Text {
  struct Text *next;
  u64 hash;
  u64 size;
  char text[];
} Text;

static Text *firstTexts[64];
static Text **texts;
static u64 textSlots; /* a power of two */
static u64 textCount;

static void growTexts(void) {
  const u64 slots = textSlots * 4;
  Text **larger = calloc(slots, sizeof(Text *));
  u64 i;
  if (larger == NULL) { return; } /* the lists only get longer */
  for (i = 0; i < textSlots; i++) {
    Text *each = texts[i];
    while (each != NULL) {
      Text *next = each->next;
      Text **slot = &larger[each->hash & (slots - 1)];
      each->next = *slot;
      *slot = each;
      each = next;
    }
  }
  if (texts != firstTexts) { free(texts); }
  texts = larger;
  textSlots = slots;
}

static char *keepText(const char *name, u64 length, const char *value) {
  const u64 rest = strlen(value) + 1;
  const u64 size = length + 1 + rest;
  u64 hash = 0xcbf29ce484222325ul;
  u64 i;
  Text *each;
  if (textSlots == 0) {
    texts = firstTexts;
    textSlots = 64;
  }
  for (i = 0; i < length; i++) { hash = (hash ^ (u8)name[i]) * 0x100000001b3ul; }
  for (i = 0; i < rest; i++) { hash = (hash ^ (u8)value[i]) * 0x100000001b3ul; }
  hash ^= hash >> 32;
  for (each = texts[hash & (textSlots - 1)]; each != NULL; each = each->next) {
    if (each->hash == hash && each->size == size && memcmp(each->text, name, length) == 0
        && each->text[length] == '=' && memcmp(each->text + length + 1, value, rest) == 0) {
      return each->text;
    }
  }
  each = malloc(sizeof(Text) + size);
  if (each == NULL) { return NULL; }
  if (textCount >= textSlots * 2) { growTexts(); }
  textCount++;
  memcpy(each->text, name, length);
  each->text[length] = '=';
  memcpy(each->text + length + 1, value, rest);
  each->hash = hash;
  each->size = size;
  each->next = texts[hash & (textSlots - 1)];
  texts[hash & (textSlots - 1)] = each;
  return each->text;
}

static int badName(const char *name) {
  if (name == NULL || name[0] == 0) { return 1; }
  for (; *name != 0; name++) {
    if (*name == '=') { return 1; }
  }
  return 0;
}

int setenv(const char *name, const char *value, int replace) {
  u64 length;
  u64 count = 0;
  char **entry;
  char *text;
  if (badName(name)) { return (int)fail(EINVAL); }
  length = strlen(name);
  entry = findVariable(name, length);
  if (entry != NULL && !replace) { return 0; }
  text = keepText(name, length, value);
  if (text == NULL) { return -1; }
  if (entry == NULL) {
    char **list;
    const int own = environ == ownEnvironment;
    while (environ != NULL && environ[count] != NULL) { count++; }
    list = realloc(own ? ownEnvironment : NULL, (count + 2) * sizeof(char *));
    if (list == NULL) { return -1; }
    if (!own) {
      memcpy(list, environ, count * sizeof(char *));
      free(ownEnvironment);
    }
    ownEnvironment = list;
    environ = list;
    entry = list + count;
    entry[1] = NULL;
  }
  *entry = text;
  return 0;
}

int unsetenv(const char *name) {
  char **entry;
  if (badName(name)) { return (int)fail(EINVAL); }
  while ((entry = findVariable(name, strlen(name))) != NULL) {
    do { entry[0] = entry[1]; } while (*entry++ != NULL);
  }
  return 0;
}

int clearenv(void) {
  if (environ == ownEnvironment) {
    free(ownEnvironment);
    ownEnvironment = NULL;
  }
  environ = NULL;
  return 0;
}

/* ---- Clock ---- */

typedef struct Header {
  u32 type;
  u32 flags;
  u64 offset;
  u64 address;
  u64 physical;
  u64 fileSize;
  u64 memorySize;
  u64 alignment;
} Header;

typedef struct Symbol {
  u32 name;
  u8 info;
  u8 other;
  u16 section;
  u64 value;
  u64 size;
} Symbol;

static u64 kernelImage;                      /* the library that the kernel maps into each process */
static int (*kernelClock)(int clock, void *out);

static int slowClock(int clock, void *out) {
  return (int)__silk_rt_syscall(clock, (i64)out, 0, 0, 0, 0, SYS_clock_gettime);
}

/* Reading the clock through the kernel's library avoids a system call. */
static void findClock(void) {
  const u8 *image = (const u8 *)kernelImage;
  const Header *headers;
  const u64 *dynamic = NULL;
  const Symbol *symbols = NULL;
  const char *names = NULL;
  const u32 *table = NULL;
  u64 base = 0;
  u64 i;
  kernelClock = slowClock;
  if (image == NULL) { return; }
  headers = (const Header *)(image + *(const u64 *)(image + 32));
  for (i = 0; i < *(const u16 *)(image + 56); i++) {
    if (headers[i].type == 1) { base = kernelImage + headers[i].offset - headers[i].address; }
    if (headers[i].type == 2) { dynamic = (const u64 *)(image + headers[i].offset); }
  }
  if (dynamic == NULL) { return; }
  for (; dynamic[0] != 0; dynamic += 2) {
    if (dynamic[0] == 4) { table = (const u32 *)(base + dynamic[1]); }
    if (dynamic[0] == 5) { names = (const char *)(base + dynamic[1]); }
    if (dynamic[0] == 6) { symbols = (const Symbol *)(base + dynamic[1]); }
  }
  if (table == NULL || names == NULL || symbols == NULL) { return; }
  for (i = 0; i < table[1]; i++) {
    if (symbols[i].section != 0 && memcmp(names + symbols[i].name, "__vdso_clock_gettime", 21) == 0) {
      kernelClock = (int (*)(int, void *))(base + symbols[i].value);
      return;
    }
  }
}

int clock_gettime(int clock, void *out) {
  if (kernelClock == NULL) { findClock(); }
  return (int)check(kernelClock(clock, out));
}

/* ---- Start ---- */

#ifndef SILK_RT_OWN_START
typedef void Initializer(int argc, char **argv, char **envp);
HIDDEN extern Initializer *__init_array_start[];
HIDDEN extern Initializer *__init_array_end[];

/* `stack` has the argument count, the arguments, the environment and the auxiliary vector. Until the
   relocations are applied, this must not touch any other data, since even its address may be read
   from a table that needs relocating. */
HIDDEN void __silk_rt_start(i64 *stack) {
  const int argc = (int)stack[0];
  char **argv = (char **)(stack + 1);
  char **envp = argv + argc + 1;
  const u64 *extra = (const u64 *)envp;
  const Header *headers = NULL;
  static const Header noLocals = {.alignment = 1};
  const Header *local = &noLocals;
  u64 count = 0;
  u64 base = 0;
  u64 random = 0;
  u64 image = 0;
  u64 i;
  Initializer **each;
  while (*extra != 0) { extra++; }
  for (extra++; extra[0] != 0; extra += 2) {
    if (extra[0] == 3) { headers = (const Header *)extra[1]; }
    if (extra[0] == 5) { count = extra[1]; }
    if (extra[0] == 25) { random = extra[1]; }
    if (extra[0] == 33) { image = extra[1]; }
  }
  for (i = 0; i < count; i++) {
    if (headers[i].type == 6) { base = (u64)headers - headers[i].address; }
  }
  for (i = 0; i < count; i++) {
    if (headers[i].type == 7) { local = &headers[i]; }
    if (headers[i].type == 2) {
      const u64 *dynamic = (const u64 *)(base + headers[i].address);
      const u64 *entry = NULL;
      u64 size = 0;
      for (; dynamic[0] != 0; dynamic += 2) {
        if (dynamic[0] == 7) { entry = (const u64 *)(base + dynamic[1]); }
        if (dynamic[0] == 8) { size = dynamic[1]; }
      }
      /* The linker only leaves relative relocations in such a program. */
      for (; size >= 24; size -= 24, entry += 3) { *(u64 *)(base + entry[0]) = base + entry[2]; }
    }
    if (headers[i].type == 0x6474e552) {
      /* Data that is constant once relocated comes after the dynamic section in the table. */
      const u64 from = (base + headers[i].address) & ~(PAGE - 1);
      const u64 to = (base + headers[i].address + headers[i].memorySize) & ~(PAGE - 1);
      if (to > from) { __silk_rt_syscall((i64)from, (i64)(to - from), 1, 0, 0, 0, SYS_mprotect); }
    }
  }
  environ = envp;
  if (argc > 0) { __silk_rt_program = argv[0]; }
  kernelImage = image;
  {
    /* Thread-local data ends at the thread pointer, which holds its own address. Objects from other
     * compilers may use that without having such data. */
    static u8 space[2048] __attribute__((aligned(64)));
    const u64 alignment = local->alignment < 64 ? 64 : local->alignment;
    const u64 size = (local->memorySize + local->alignment - 1) & ~(local->alignment - 1);
    const u64 length = size + alignment + 64;
    u8 *block = space;
    u64 *self;
    if (length > sizeof(space) || alignment > 64) {
      const i64 at = map(length);
      if (at < 0 && at >= -4095) { _exit(127); }
      block = (u8 *)at;
    }
    self = (u64 *)(((u64)block + size + alignment - 1) & ~(alignment - 1));
    memcpy((u8 *)self - size, (const void *)(base + local->address), local->fileSize);
    self[0] = (u64)self;
    self[2] = (u64)self;
    if (random != 0) { self[5] = *(const u64 *)random & ~0xfful; }
    __silk_rt_syscall(0x1002, (i64)self, 0, 0, 0, 0, SYS_arch_prctl);
  }
  for (each = __init_array_start; each < __init_array_end; each++) { (*each)(argc, argv, envp); }
  __silk_rt_exit(main(argc, argv, envp));
  __builtin_unreachable();
}
#endif
