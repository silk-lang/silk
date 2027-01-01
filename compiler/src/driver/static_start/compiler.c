/*
 * Start-up code for the compiler itself, for x86-64 Linux.
 *
 * A parallel build of a C project starts the compiler for each file, and a small file takes less time
 * to compile than the dynamic linker and glibc take to start: they look at the processor with dozens
 * of `cpuid` instructions, each of which a virtual machine hands to its host, map libc, and look up
 * a hundred names. The Direct backend needs little from libc, all of which is here or in `start.c`.
 *
 * The linker makes the usual dynamic executable, but names no interpreter, and `__silk_own_start` as
 * its entry point: `-Wl,--no-dynamic-linker -Wl,-e,__silk_own_start`. The Direct linker does so when it
 * finds that name. The kernel then starts the code here, which
 *  - applies the relocations and points every imported name at a function here, or
 *  - loads the dynamic linker as the kernel would have done, which goes on as always. It does so for
 *    LLVM, which needs a real libc, for preloaded libraries, where a name is not known here, and with
 *    SILK_SYSTEM_LIBC in the environment.
 * A compile that turns to LLVM later than that starts anew with SILK_SYSTEM_LIBC.
 *
 * `build-compiler.sh` makes the two objects to link with. Without them, the compiler is an ordinary
 * dynamic executable.
 */

#define SILK_RT_OWN_START
#define SILK_RT_PER_THREAD _Thread_local
#define SILK_RT_AFTER_HEAP "compiler_heap.h"
/* The compiler fills nearly all of what it allocates. Most of its processes in a build that starts one
   for each file need less than 4 MiB. */
#define ORDINARY (4ul << 20)
#define FILL (64ul << 10)
#define FILLED (120ul << 10)

/* The names in `start.c` must not take the place of those in glibc when that is in use. */
#define __errno_location own_errno_location
#define environ own_environ
#define _exit own_exit
#define abort own_abort
#define getpid own_getpid
#define getuid own_getuid
#define sched_yield own_sched_yield
#define syscall own_syscall
#define nanosleep own_nanosleep
#define malloc heap_malloc
#define free heap_free
#define calloc heap_calloc
#define realloc heap_realloc
#define aligned_alloc heap_aligned_alloc
#define posix_memalign heap_posix_memalign
#define mallopt own_mallopt
#define sbrk own_sbrk
#define mmap own_mmap
#define munmap own_munmap
#define mprotect own_mprotect
#define madvise own_madvise
#define read own_read
#define write own_write
#define pread own_pread
#define pwrite own_pwrite
#define lseek own_lseek
#define close own_close
#define fsync own_fsync
#define flock own_flock
#define truncate own_truncate
#define ftruncate own_ftruncate
#define access own_access
#define chmod own_chmod
#define mkdir own_mkdir
#define rmdir own_rmdir
#define rename own_rename
#define symlink own_symlink
#define readlink own_readlink
#define link own_link
#define unlink own_unlink
#define fchmod own_fchmod
#define chown own_chown
#define fchown own_fchown
#define lchown own_lchown
#define umask own_umask
#define mkfifo own_mkfifo
#define chdir own_chdir
#define fchdir own_fchdir
#define mkdirat own_mkdirat
#define unlinkat own_unlinkat
#define renameat own_renameat
#define linkat own_linkat
#define symlinkat own_symlinkat
#define readlinkat own_readlinkat
#define utimensat own_utimensat
#define futimens own_futimens
#define open own_open
#define fcntl own_fcntl
#define __xstat own_xstat
#define __lxstat own_lxstat
#define __fxstat own_fxstat
#define isatty own_isatty
#define opendir own_opendir
#define readdir own_readdir
#define closedir own_closedir
#define ttyname own_ttyname
#define getcwd own_getcwd
#define mkdtemp own_mkdtemp
#define realpath own_realpath
#define getenv own_getenv
#define setenv own_setenv
#define unsetenv own_unsetenv
#define clearenv own_clearenv
#define clock_gettime own_clock_gettime

#pragma GCC visibility push(hidden)
enum { SYS_futex = 202 };
#include "start.c"
void *memchr(const void *data, int byte, u64 size);
int bcmp(const void *a, const void *b, u64 size);
#pragma GCC visibility pop

enum { EPERM = 1, EAGAIN = 11, ENOEXEC = 8, ENOTDIR = 20 };

/* ---- Threads ---- */

typedef struct Thread {
  struct Thread *self; /* at the thread pointer, as x86-64 wants it */
  u64 unused;
  struct Thread *selfAgain;
  u64 others[2];
  u64 guard; /* where code with a stack protector looks */
  struct Thread *next;
  int number;  /* cleared by the kernel once the thread no longer uses its stack */
  int isLoose; /* nobody will join it, or somebody has */
  void *(*run)(void *);
  void *argument;
  void *result;
  u64 size; /* of its memory, which ends after this structure */
  void *values[16];
} Thread;

#define LEAST_STACK (8ul << 20)

static const Header *locals;
static u64 loadedAt;
static u64 guard;
static Thread *threads; /* all that were ever started; their memory is used again */
static int threadLock;
static void (*atThreadEnd[16])(void *);
static u32 keyCount;

i64 own_clone(i64 flags, void *stack, int *number, int *cleared, void *pointer) __attribute__((visibility("hidden")));
__asm__(
  ".text\n.hidden own_clone\n.globl own_clone\n.type own_clone,@function\nown_clone:\n"
  "  mov %rcx, %r10\n  mov $56, %eax\n  syscall\n  test %rax, %rax\n  jz 1f\n  ret\n"
  "1:\n  xor %ebp, %ebp\n  mov %fs:0, %rdi\n  call own_thread_main\n  hlt\n.size own_clone,.-own_clone\n");

static Thread *current(void) {
  Thread *self;
  __asm__("mov %%fs:0, %0" : "=r"(self));
  return self;
}

HIDDEN __attribute__((used)) void own_thread_main(Thread *self) {
  int round;
  self->result = self->run(self->argument);
  for (round = 0; round < 4; round++) {
    int isDone = 1;
    u32 i;
    for (i = 0; i < 16; i++) {
      void *value = self->values[i];
      if (value == NULL || atThreadEnd[i] == NULL) { continue; }
      self->values[i] = NULL;
      atThreadEnd[i](value);
      isDone = 0;
    }
    if (isDone) { break; }
  }
  for (;;) { __silk_rt_syscall(0, 0, 0, 0, 0, 0, 60); }
}

/* Thread-local data ends at the thread pointer. */
static u64 localSize(void) {
  return locals == NULL ? 0 : (locals->memorySize + locals->alignment - 1) & ~(locals->alignment - 1);
}

static void setUpThread(Thread *t) {
  const u64 size = localSize();
  if (size != 0) {
    memcpy((u8 *)t - size, (const void *)(loadedAt + locals->address), locals->fileSize);
    memset((u8 *)t - size + locals->fileSize, 0, size - locals->fileSize);
  }
  t->self = t;
  t->selfAgain = t;
  t->guard = guard;
}

/* The only thing in the attributes is the size of the stack. */
static int own_pthread_attr_init(u64 *attributes) {
  attributes[0] = 0;
  return 0;
}

static int own_pthread_attr_destroy(u64 *attributes) {
  (void)attributes;
  return 0;
}

static int own_pthread_attr_setstacksize(u64 *attributes, u64 size) {
  if (size < 4 * PAGE) { return EINVAL; }
  attributes[0] = size;
  return 0;
}

/* As large as the user lets that of the first thread be (`ulimit -s`), so that either can compile a deeply
   nested file. It takes no memory before it is used. */
static u64 stackSize(void) {
  static u64 known;
  u64 limits[2];
  u64 size = __atomic_load_n(&known, __ATOMIC_RELAXED);
  if (size != 0) { return size; }
  size = LEAST_STACK;
  if (__silk_rt_syscall(0, 3, 0, (i64)limits, 0, 0, 302) == 0 && limits[0] > size && limits[0] < 1ul << 40) { size = limits[0]; }
  __atomic_store_n(&known, size, __ATOMIC_RELAXED);
  return size;
}

static int own_getrlimit(int which, u64 *limits) { return (int)CALL4(302, 0, which, 0, limits); }
static int own_setrlimit(int which, const u64 *limits) { return (int)CALL4(302, 0, which, limits, 0); }

static int startThread(u64 *out, u64 stack, void *(*run)(void *), void *argument) {
  const u64 size = (stack + localSize() + sizeof(Thread) + 2 * PAGE - 1) & ~(PAGE - 1); /* with a guard page */
  Thread *t;
  i64 result;
  isShared = 1;
  lock(&threadLock);
  for (t = threads; t != NULL; t = t->next) {
    if (t->isLoose && t->size == size && __atomic_load_n(&t->number, __ATOMIC_ACQUIRE) == 0) { break; }
  }
  if (t == NULL) {
    const i64 at = __silk_rt_syscall(0, (i64)size, 3, 0x20022 | 0x4000, -1, 0, SYS_mmap);
    if (at < 0 && at >= -4095) {
      unlock(&threadLock);
      return EAGAIN;
    }
    __silk_rt_syscall(at, PAGE, 0, 0, 0, 0, SYS_mprotect);
    t = (Thread *)(((u64)at + size - sizeof(Thread)) & ~63ul);
    t->size = size;
    t->next = threads;
    threads = t;
  }
  t->isLoose = 0;
  t->number = 1;
  unlock(&threadLock);
  setUpThread(t);
  memset(t->values, 0, sizeof(t->values));
  t->run = run;
  t->argument = argument;
  /* memory, directories, files, signal handlers, process and semaphores are shared */
  result = own_clone(0x3d0f00, (void *)(((u64)t - localSize()) & ~63ul), &t->number, &t->number, t);
  if (result < 0) {
    t->number = 0;
    __atomic_store_n(&t->isLoose, 1, __ATOMIC_RELEASE);
    return EAGAIN;
  }
  *out = (u64)t;
  return 0;
}

static int own_pthread_create(u64 *out, const u64 *attributes, void *(*run)(void *), void *argument) {
  int result;
  if (attributes != NULL && attributes[0] != 0) { return startThread(out, attributes[0], run, argument); }
  result = startThread(out, stackSize(), run, argument);
  return result != 0 && stackSize() > LEAST_STACK ? startThread(out, LEAST_STACK, run, argument) : result;
}

static int own_pthread_join(u64 thread, void **result) {
  Thread *t = (Thread *)thread;
  int number;
  while ((number = __atomic_load_n(&t->number, __ATOMIC_ACQUIRE)) != 0) { waitFor(&t->number, number, 0); }
  if (result != NULL) { *result = t->result; }
  __atomic_store_n(&t->isLoose, 1, __ATOMIC_RELEASE);
  return 0;
}

static int own_pthread_detach(u64 thread) {
  __atomic_store_n(&((Thread *)thread)->isLoose, 1, __ATOMIC_RELEASE);
  return 0;
}

static int own_pthread_key_create(u32 *key, void (*atEnd)(void *)) {
  const u32 index = __atomic_fetch_add(&keyCount, 1, __ATOMIC_RELAXED);
  if (index >= 16) { return EAGAIN; }
  atThreadEnd[index] = atEnd;
  *key = index;
  return 0;
}

static int own_pthread_setspecific(u32 key, const void *value) {
  if (key >= 16) { return EINVAL; }
  current()->values[key] = (void *)value;
  return 0;
}

static void *own_pthread_getspecific(u32 key) { return key < 16 ? current()->values[key] : NULL; }

/* ---- Division ---- */

typedef unsigned __int128 u128;

/* `high` is less than `by`. */
static u64 divideWords(u64 high, u64 low, u64 by, u64 *rest) {
  u64 result;
  __asm__("divq %4" : "=a"(result), "=d"(*rest) : "a"(low), "d"(high), "r"(by) : "cc");
  return result;
}

static u128 divide(u128 a, u128 b, u128 *rest) {
  const u64 above = (u64)(b >> 64);
  u64 result;
  u64 left;
  if (above == 0) {
    const u64 by = (u64)b;
    const u64 first = (u64)(a >> 64) / by;
    result = divideWords((u64)(a >> 64) % by, (u64)a, by, &left);
    *rest = left;
    return (u128)first << 64 | result;
  }
  {
    /* The upper half of the divisor, moved up until its highest bit is set, gives the result or one more. */
    const int spare = __builtin_clzl(above);
    result = divideWords((u64)(a >> 65), (u64)(a >> 1), (u64)(b << spare >> 64), &left) >> (63 - spare);
  }
  if (result != 0) { result--; }
  *rest = a - result * b;
  if (*rest >= b) {
    *rest -= b;
    result++;
  }
  return result;
}

/* LLVM calls these for numbers of 128 bits. They are defined here under their own names, as the linker
   takes them from libgcc otherwise, and that can be a shared library. */
HIDDEN u128 __udivti3(u128 a, u128 b) {
  u128 rest;
  return divide(a, b, &rest);
}

HIDDEN u128 __umodti3(u128 a, u128 b) {
  u128 rest;
  divide(a, b, &rest);
  return rest;
}

HIDDEN __int128 __divti3(__int128 a, __int128 b) {
  const u128 result = __udivti3(a < 0 ? -(u128)a : (u128)a, b < 0 ? -(u128)b : (u128)b);
  return (__int128)((a < 0) != (b < 0) ? -result : result);
}

HIDDEN __int128 __modti3(__int128 a, __int128 b) {
  const u128 rest = __umodti3(a < 0 ? -(u128)a : (u128)a, b < 0 ? -(u128)b : (u128)b);
  return (__int128)(a < 0 ? -rest : rest);
}

/* ---- Processes ---- */

static int own_fork(void) {
  /* Only the calling thread goes on in the child, so no other one may have the lock. */
  i64 result;
  lockHeap();
  result = check(__silk_rt_syscall(0, 0, 0, 0, 0, 0, 57));
  unlockHeap();
  if (result == 0) { threadLock = 0; }
  return (int)result;
}

static int own_execve(const char *path, char **argv, char **envp) { return (int)CALL3(59, path, argv, envp); }

static int run(const char *path, char **argv, char **envp) {
  own_execve(path, argv, envp);
  if (lastError == ENOEXEC) { /* a script without a first line that tells who reads it */
    char **shell;
    u64 count = 0;
    while (argv[count] != NULL) { count++; }
    shell = (char **)malloc((count + 3) * sizeof(char *));
    if (shell == NULL) { return -1; }
    shell[0] = "/bin/sh";
    shell[1] = (char *)path;
    shell[2] = NULL;
    if (count > 1) { memcpy(shell + 2, argv + 1, count * sizeof(char *)); }
    own_execve(shell[0], shell, envp);
    free(shell);
  }
  return -1;
}

static int own_execvpe(const char *name, char **argv, char **envp) {
  const char *at = getenv("PATH");
  const u64 length = strlen(name);
  char path[8192];
  int isDenied = 0;
  u64 i;
  if (length == 0) { return (int)fail(ENOENT); }
  for (i = 0; i < length; i++) {
    if (name[i] == '/') { return run(name, argv, envp); }
  }
  if (at == NULL) { at = "/bin:/usr/bin"; }
  for (;;) {
    u64 size = 0;
    while (at[size] != 0 && at[size] != ':') { size++; }
    if (size + length + 2 <= sizeof(path)) {
      memcpy(path, at, size);
      if (size != 0) { path[size] = '/'; }
      memcpy(path + size + (size != 0), name, length + 1);
      run(path, argv, envp);
      if (lastError == EACCES) {
        isDenied = 1;
      } else if (lastError != ENOENT && lastError != ENOTDIR && lastError != ENODEV) {
        return -1;
      }
    }
    if (at[size] == 0) { return (int)fail(isDenied ? EACCES : ENOENT); }
    at += size + 1;
  }
}

static int own_execvp(const char *name, char **argv) { return own_execvpe(name, argv, environ); }

static int own_waitpid(int process, int *status, int options) { return (int)CALL4(61, process, status, options, 0); }
static int own_kill(int process, int number) { return (int)CALL2(62, process, number); }
static int own_pipe(int *ends) { return (int)CALL1(22, ends); }
static int own_dup2(int from, int to) { return (int)CALL2(33, from, to); }
static int own_setsid(void) { return (int)CALL0(112); }

static int own_nice(int by) {
  const i64 now = CALL2(140, 0, 0); /* 20 less the value */
  i64 next = 20 - now + by;
  if (now < 0) { return -1; }
  next = next < -20 ? -20 : next > 19 ? 19 : next;
  if (CALL3(141, 0, 0, next) < 0) {
    if (lastError == EACCES) { lastError = EPERM; }
    return -1;
  }
  return (int)next;
}

HIDDEN void own_restore(void);
__asm__(".text\n.hidden own_restore\n.globl own_restore\n.type own_restore,@function\nown_restore:\n  mov $15, %eax\n  syscall\n"
  ".size own_restore,.-own_restore\n");

typedef struct Action {
  void *handler;
  u64 flags;
  void (*restore)(void);
  u64 blocked;
} Action;

static void *own_signal(int number, void *handler) {
  /* interrupted calls go on, as with glibc */
  const Action action = {.handler = handler, .flags = 0x10000000 | 0x04000000, .restore = own_restore, .blocked = 0};
  Action before;
  return CALL4(SYS_rt_sigaction, number, &action, &before, 8) < 0 ? (void *)-1 : before.handler;
}

/* `struct sigaction` of glibc */
typedef struct LibcAction {
  void *handler;
  u64 blocked[16];
  int flags;
  void (*restore)(void);
} LibcAction;

static int own_sigaction(int number, const LibcAction *wanted, LibcAction *before) {
  Action action;
  Action old;
  if (wanted) {
    action.handler = wanted->handler;
    action.flags = (u64)(unsigned)wanted->flags | 0x04000000;
    action.restore = own_restore;
    action.blocked = wanted->blocked[0];
  }
  if (CALL4(SYS_rt_sigaction, number, wanted ? &action : 0, &old, 8) < 0) { return -1; }
  if (before) {
    int i;
    before->handler = old.handler;
    before->blocked[0] = old.blocked;
    for (i = 1; i < 16; i++) { before->blocked[i] = 0; }
    before->flags = (int)old.flags;
    before->restore = old.restore;
  }
  return 0;
}

static int own_sigaltstack(const void *stack, void *before) { return (int)CALL2(131, stack, before); }

static int readCount(void) {
  char text[256];
  const int fd = open("/sys/devices/system/cpu/online", 02000000, 0);
  i64 size;
  i64 at = 0;
  int count = 0;
  if (fd < 0) { return 0; }
  size = read(fd, text, sizeof(text) - 1);
  close(fd);
  while (at < size && text[at] >= '0' && text[at] <= '9') { /* such as 0-3,8-11 */
    int range[2];
    int i;
    for (i = 0; i < 2; i++) {
      int value = 0;
      while (at < size && text[at] >= '0' && text[at] <= '9') { value = value * 10 + (text[at++] - '0'); }
      range[i] = value;
      if (i == 0) {
        range[1] = value;
        if (at >= size || text[at] != '-') { break; }
        at++;
      }
    }
    count += range[1] - range[0] + 1;
    if (at < size && text[at] == ',') { at++; }
  }
  return count;
}

static i64 own_sysconf(int name) {
  if (name == 30) { return PAGE; }
  if (name == 83 || name == 84) {
    const int count = readCount();
    u64 allowed[128];
    i64 bytes;
    i64 bits = 0;
    if (count > 0) { return count; }
    bytes = __silk_rt_syscall(0, sizeof(allowed), (i64)allowed, 0, 0, 0, 204);
    for (; bytes > 0; bytes -= 8) {
      u64 word = allowed[bytes / 8 - 1];
      for (; word != 0; word &= word - 1) { bits++; }
    }
    return bits > 0 ? bits : 1;
  }
  return fail(EINVAL);
}

/* ---- Files and sockets ---- */

static int own_stat(const char *path, void *out) { return __xstat(1, path, out); }
static int own_lstat(const char *path, void *out) { return __lxstat(1, path, out); }
static int own_fstat(int fd, void *out) { return __fxstat(1, fd, out); }

static int own_mkstemp(char *pattern) {
  static const char letters[] = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
  const u64 length = strlen(pattern);
  int tries;
  if (length < 6 || memcmp(pattern + length - 6, "XXXXXX", 6) != 0) { return (int)fail(EINVAL); }
  for (tries = 0; tries < 1000; tries++) {
    u8 random[6];
    int fd;
    int i;
    if (CALL3(SYS_getrandom, random, 6, 0) != 6) { return -1; }
    for (i = 0; i < 6; i++) { pattern[length - 6 + (u64)i] = letters[random[i] % 62]; }
    fd = open(pattern, 2 | 0100 | 0200, 0600); /* new, for reading and writing */
    if (fd >= 0 || lastError != EEXIST) { return fd; }
  }
  return -1;
}

static int own_renameat2(int fromDir, const char *from, int toDir, const char *to, u32 flags) {
  return (int)check(__silk_rt_syscall(fromDir, (i64)from, toDir, (i64)to, flags, 0, 316));
}

static int own_inotify_init1(int flags) { return (int)CALL1(294, flags); }
static int own_inotify_add_watch(int fd, const char *path, u32 mask) { return (int)CALL3(254, fd, path, mask); }
static int own_ioctl(int fd, u64 request, i64 argument) { return (int)CALL3(SYS_ioctl, fd, request, argument); }
static int own_poll(void *entries, u64 count, int wait) { return (int)CALL3(7, entries, count, wait); }
static int own_socket(int family, int type, int protocol) { return (int)CALL3(41, family, type, protocol); }
static int own_connect(int fd, const void *name, u32 size) { return (int)CALL3(42, fd, name, size); }
static int own_accept(int fd, void *name, u32 *size) { return (int)CALL3(43, fd, name, size); }
static int own_bind(int fd, const void *name, u32 size) { return (int)CALL3(49, fd, name, size); }
static int own_listen(int fd, int waiting) { return (int)CALL2(50, fd, waiting); }
static int own_shutdown(int fd, int how) { return (int)CALL2(48, fd, how); }

static i64 own_send(int fd, const void *data, u64 size, int flags) {
  return check(__silk_rt_syscall(fd, (i64)data, (i64)size, flags, 0, 0, 44));
}

static i64 own_recv(int fd, void *data, u64 size, int flags) {
  return check(__silk_rt_syscall(fd, (i64)data, (i64)size, flags, 0, 0, 45));
}

static int own_getsockopt(int fd, int level, int name, void *value, u32 *size) {
  return (int)check(__silk_rt_syscall(fd, level, name, (i64)value, (i64)size, 0, 55));
}

static int own_setsockopt(int fd, int level, int name, const void *value, u32 size) {
  return (int)check(__silk_rt_syscall(fd, level, name, (i64)value, size, 0, 54));
}

/* ---- Numbers ---- */

/* The value of a decimal number, rounded to `precision` bits, as for `strtod` in the default locale.
   Neither infinities nor other bases: the compiler reads those itself. The digits become a large
   integer, times a power of two that leaves enough bits after the division by a power of ten. */
enum { WORDS = 512, DIGITS = 800 };

static double decimal(const char *text, char **end, int precision, int least) {
  static const double powers[] = {1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13,
    1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22};
  u32 words[WORDS];
  const char *at = text;
  u64 count = 1;    /* of words */
  u64 start = 0;    /* the first digit worth a look */
  i64 exponent = 0; /* of ten */
  i64 scale = 0;    /* of two */
  i64 written = 0;
  i64 digits = 0;
  i64 bits;
  u64 small = 0;
  u64 value;
  u64 i;
  int isNegative = 0;
  int isRest = 0; /* whether something nonzero was left out */
  int isDone = 0;
  int hasPoint = 0;
  union { double value; u64 bits; } out;
  while (*at == ' ' || (*at >= '\t' && *at <= '\r')) { at++; }
  if (*at == '+' || *at == '-') { isNegative = *at++ == '-'; }
  words[0] = 0;
  for (;; at++) {
    u64 carry;
    if (*at == '.' && !hasPoint) {
      hasPoint = 1;
      continue;
    }
    if (*at < '0' || *at > '9') { break; }
    isDone = 1;
    if (hasPoint) { exponent--; }
    if (digits == 0 && *at == '0') { continue; }
    if (digits >= DIGITS) {
      exponent++;
      isRest |= *at != '0';
      continue;
    }
    digits++;
    small = small * 10 + (u64)(*at - '0'); /* only used for few digits */
    carry = (u64)(*at - '0');
    for (i = 0; i < count; i++) {
      carry += (u64)words[i] * 10;
      words[i] = (u32)carry;
      carry >>= 32;
    }
    if (carry != 0) { words[count++] = (u32)carry; }
  }
  if (!isDone) {
    if (end != NULL) { *end = (char *)text; }
    return 0;
  }
  if (*at == 'e' || *at == 'E') {
    const char *next = at + 1;
    int isBelow = 0;
    if (*next == '+' || *next == '-') { isBelow = *next++ == '-'; }
    if (*next >= '0' && *next <= '9') {
      for (; *next >= '0' && *next <= '9'; next++) {
        if (written < 1000000) { written = written * 10 + (*next - '0'); }
      }
      exponent += isBelow ? -written : written;
      at = next;
    }
  }
  if (end != NULL) { *end = (char *)at; }
  out.bits = (u64)isNegative << 63;
  if (digits == 0 || digits + exponent < -400) { return out.value; }
  if (digits + exponent > 400) {
    out.bits |= 0x7fful << 52;
    return out.value;
  }
  if (precision == 53 && digits <= 15 && exponent >= -22 && exponent <= 22) {
    /* Both numbers are exact, so there is only one rounding. */
    out.value = exponent < 0 ? (double)small / powers[-exponent] : (double)small * powers[exponent];
    return isNegative ? -out.value : out.value;
  }
  for (; exponent > 0; exponent--) {
    u64 carry = 0;
    for (i = 0; i < count; i++) {
      carry += (u64)words[i] * 10;
      words[i] = (u32)carry;
      carry >>= 32;
    }
    if (carry != 0) { words[count++] = (u32)carry; }
  }
  if (exponent < 0) {
    /* 32 bits for each nine digits are more than enough. */
    const u64 more = (u64)(-exponent + 8) / 9 + 3;
    for (i = count; i-- != 0;) { words[i + more] = words[i]; }
    for (i = 0; i < more; i++) { words[i] = 0; }
    count += more;
    scale = -(i64)more * 32;
    while (exponent < 0) {
      const u32 by = exponent <= -9 ? 1000000000u : (u32)powers[-exponent];
      u64 rest = 0;
      for (i = count; i-- > start;) {
        rest = rest << 32 | words[i];
        words[i] = (u32)(rest / by);
        rest %= by;
      }
      isRest |= rest != 0;
      exponent += 9;
    }
  }
  while (count > 1 && words[count - 1] == 0) { count--; }
  /* The highest 64 bits, with the first of them set. */
  bits = (i64)count * 32;
  value = (u64)words[count - 1] << 32 | (count > 1 ? words[count - 2] : 0);
  {
    const int lead = __builtin_clzl(value);
    const u32 below = count > 2 ? words[count - 3] : 0;
    if (lead != 0) { value = value << lead | (lead == 32 ? below : (u64)below >> (32 - lead)); }
    isRest |= lead != 32 && (u32)(below << lead) != 0;
    for (i = 0; i + 3 < count; i++) { isRest |= words[i] != 0; }
    bits += scale - lead; /* the value is below 2 to this power */
  }
  {
    /* Numbers near zero have fewer bits. */
    i64 keep = bits - 1 < least ? precision - (least - (bits - 1)) : precision;
    u64 kept;
    u64 left;
    i64 power;
    if (keep < 0) { return out.value; }
    kept = keep == 0 ? 0 : value >> (64 - keep);
    left = value << keep;
    if (left > 1ul << 63 || (left == 1ul << 63 && (isRest || (kept & 1)))) { kept++; }
    if (kept == 0) { return out.value; }
    power = bits - keep; /* the result is `kept` times two to this power */
    if (bits > (precision == 53 ? 1024 : 128) || (bits == (precision == 53 ? 1024 : 128) && kept >> precision)) {
      out.bits |= 0x7fful << 52;
      return out.value;
    }
    {
      union { double value; u64 bits; } factor;
      out.value = (double)kept;
      if (power < -1000) {
        out.value *= 0x1p-1000;
        /* The product with the rest is exact, since `kept` has only the bits that fit. */
        power += 1000;
      } else if (power > 900) {
        out.value *= 0x1p900;
        power -= 900;
      }
      factor.bits = (u64)(power + 1023) << 52;
      out.value *= factor.value;
      return isNegative ? -out.value : out.value;
    }
  }
}

static double own_strtod(const char *text, char **end) { return decimal(text, end, 53, -1022); }
static float own_strtof(const char *text, char **end) { return (float)decimal(text, end, 24, -126); }

/* ---- Libraries ---- */

static const char *startedAs;

static void startAnew(void) {
  char **envp = environ;
  char *link = "/proc/self/exe";
  extern HIDDEN i64 *own_stack;
  if (getenv("SILK_SYSTEM_LIBC") == NULL && setenv("SILK_SYSTEM_LIBC", "1", 1) == 0) { envp = environ; }
  own_execve(link, (char **)(own_stack + 1), envp);
  /* Without /proc, the name that the kernel started. */
  if (startedAs != NULL) { own_execve(startedAs, (char **)(own_stack + 1), envp); }
}

/* Libraries need the real libc, so the whole command starts again with it. */
static void *own_dlopen(const char *name, int flags) {
  (void)name;
  (void)flags;
  startAnew();
  return NULL;
}

static void *own_dlsym(void *library, const char *name) {
  (void)library;
  (void)name;
  return NULL;
}

/* ---- Start ---- */

typedef struct Name {
  const char *name;
  const void *at;
} Name;

/* In the order of `strcmp`. */
static const Name names[] = {
  {"__environ", &environ},
  {"__errno_location", __errno_location},
  {"__fxstat", __fxstat},
  {"__lxstat", __lxstat},
  {"__xstat", __xstat},
  {"_exit", _exit},
  {"abort", abort},
  {"accept", own_accept},
  {"access", access},
  {"aligned_alloc", aligned_alloc},
  {"bcmp", bcmp},
  {"bind", own_bind},
  {"calloc", calloc},
  {"chdir", chdir},
  {"chmod", chmod},
  {"chown", chown},
  {"clearenv", clearenv},
  {"clock_gettime", clock_gettime},
  {"close", close},
  {"closedir", closedir},
  {"connect", own_connect},
  {"dlopen", own_dlopen},
  {"dlsym", own_dlsym},
  {"dup2", own_dup2},
  {"environ", &environ},
  {"execve", own_execve},
  {"execvp", own_execvp},
  {"execvpe", own_execvpe},
  {"fchdir", fchdir},
  {"fchmod", fchmod},
  {"fchown", fchown},
  {"fcntl", fcntl},
  {"flock", flock},
  {"fork", own_fork},
  {"free", free},
  {"fstat", own_fstat},
  {"fsync", fsync},
  {"ftruncate", ftruncate},
  {"futimens", futimens},
  {"getcwd", getcwd},
  {"getenv", getenv},
  {"getpid", getpid},
  {"getrlimit", own_getrlimit},
  {"getsockopt", own_getsockopt},
  {"getuid", getuid},
  {"inotify_add_watch", own_inotify_add_watch},
  {"inotify_init1", own_inotify_init1},
  {"ioctl", own_ioctl},
  {"isatty", isatty},
  {"kill", own_kill},
  {"lchown", lchown},
  {"link", link},
  {"linkat", linkat},
  {"listen", own_listen},
  {"lseek", lseek},
  {"lstat", own_lstat},
  {"madvise", madvise},
  {"malloc", malloc},
  {"mallopt", mallopt},
  {"memchr", memchr},
  {"memcmp", memcmp},
  {"memcpy", memcpy},
  {"memmove", memmove},
  {"memset", memset},
  {"mkdir", mkdir},
  {"mkdirat", mkdirat},
  {"mkdtemp", mkdtemp},
  {"mkfifo", mkfifo},
  {"mkstemp", own_mkstemp},
  {"mmap", mmap},
  {"mprotect", mprotect},
  {"munmap", munmap},
  {"nanosleep", nanosleep},
  {"nice", own_nice},
  {"open", open},
  {"opendir", opendir},
  {"pipe", own_pipe},
  {"poll", own_poll},
  {"posix_memalign", posix_memalign},
  {"pread", pread},
  {"pthread_attr_destroy", own_pthread_attr_destroy},
  {"pthread_attr_init", own_pthread_attr_init},
  {"pthread_attr_setstacksize", own_pthread_attr_setstacksize},
  {"pthread_create", own_pthread_create},
  {"pthread_detach", own_pthread_detach},
  {"pthread_getspecific", own_pthread_getspecific},
  {"pthread_join", own_pthread_join},
  {"pthread_key_create", own_pthread_key_create},
  {"pthread_setspecific", own_pthread_setspecific},
  {"pwrite", pwrite},
  {"read", read},
  {"readdir", readdir},
  {"readlink", readlink},
  {"readlinkat", readlinkat},
  {"realloc", realloc},
  {"realpath", realpath},
  {"recv", own_recv},
  {"rename", rename},
  {"renameat", renameat},
  {"renameat2", own_renameat2},
  {"rmdir", rmdir},
  {"sbrk", sbrk},
  {"sched_yield", sched_yield},
  {"send", own_send},
  {"setenv", setenv},
  {"setrlimit", own_setrlimit},
  {"setsid", own_setsid},
  {"setsockopt", own_setsockopt},
  {"shutdown", own_shutdown},
  {"sigaction", own_sigaction},
  {"sigaltstack", own_sigaltstack},
  {"signal", own_signal},
  {"socket", own_socket},
  {"stat", own_stat},
  {"strlen", strlen},
  {"strtod", own_strtod},
  {"strtof", own_strtof},
  {"symlink", symlink},
  {"symlinkat", symlinkat},
  {"syscall", syscall},
  {"sysconf", own_sysconf},
  {"truncate", truncate},
  {"ttyname", ttyname},
  {"umask", umask},
  {"unlink", unlink},
  {"unlinkat", unlinkat},
  {"unsetenv", unsetenv},
  {"utimensat", utimensat},
  {"waitpid", own_waitpid},
  {"write", write},
};

/* What to call for `name`, or null. Code that glibc's own start would have needed also has none. */
static const void *find(const char *name) {
  u64 low = 0;
  u64 high = sizeof(names) / sizeof(names[0]);
  while (low < high) {
    const u64 middle = (low + high) / 2;
    const u8 *a = (const u8 *)names[middle].name;
    const u8 *b = (const u8 *)name;
    while (*a != 0 && *a == *b) { a++; b++; }
    if (*a == *b) { return names[middle].at; }
    if (*a < *b) { low = middle + 1; } else { high = middle; }
  }
  return NULL;
}

static int startsWith(const char *text, const char *start) {
  while (*start != 0) {
    if (*text++ != *start++) { return 0; }
  }
  return 1;
}

/* Whether this command may load LLVM. A project can ask for it in its own files. */
static int mayUseLlvm(char **argv) {
  static const char projects[] = "build\0test\0task\0run\0plan\0compile\0graph\0--llvm-daemon\0--analyze-server\0lsp\0";
  const char *each = projects;
  int isDirect = 0;
  int isProject = 0;
  u64 i;
  if (argv[0] == NULL || argv[1] == NULL) { return 0; }
  for (; *each != 0; each += strlen(each) + 1) {
    if (startsWith(argv[1], each) && argv[1][strlen(each)] == 0) { isProject = 1; }
  }
  for (i = 1; argv[i] != NULL; i++) {
    const char *word = argv[i];
    if (startsWith(word, "--backend=direct")) { isDirect = 1; }
    if (startsWith(word, "--backend=llvm") || startsWith(word, "-flto") || startsWith(word, "--clang=")
        || startsWith(word, "-shared") || startsWith(word, "llvm") || startsWith(word, "--dump=")) {
      return 1;
    }
    /* Most other machines have only that backend. */
    if (startsWith(word, "--target")) {
      const char *machine = word[8] == '=' ? word + 9 : argv[i + 1];
      if (machine != NULL && !startsWith(machine, "x86_64-unknown-linux") && !startsWith(machine, "x86_64-linux")) { return 1; }
    }
  }
  return isProject && !isDirect;
}

extern HIDDEN void _start(void);
HIDDEN i64 *own_stack;

/* Do what the kernel does for a program that names an interpreter: map the dynamic linker, tell it in
   the auxiliary vector where it and the program are, and jump to it with the stack as it was. It
   reads its own name from the program headers, so it gets a copy that has one. */
static void useSystemLibc(i64 *stack, u64 *extra, u64 programBase, const Header *program, u64 programCount) {
  static const char name[] = "/lib64/ld-linux-x86-64.so.2";
  static Header copy[24];
  u64 file[512];
  const u8 *bytes = (const u8 *)file;
  const Header *headers;
  u64 count;
  u64 span = 0;
  u64 base = 0;
  u64 i;
  const i64 fd = __silk_rt_syscall((i64)name, 02000000, 0, 0, 0, 0, SYS_open);
  if (fd < 0 || __silk_rt_syscall(fd, (i64)file, sizeof(file), 0, 0, 0, SYS_read) < 64) { goto bad; }
  headers = (const Header *)(bytes + file[4]);
  count = *(const u16 *)(bytes + 56);
  if (file[4] + count * sizeof(Header) > sizeof(file)) { goto bad; }
  for (i = 0; i < count; i++) {
    if (headers[i].type == 1 && headers[i].address + headers[i].memorySize > span) {
      span = headers[i].address + headers[i].memorySize;
    }
  }
  for (i = 0; i < count; i++) {
    const Header *h = &headers[i];
    const u64 skip = h->address & (PAGE - 1);
    const int protection = (h->flags & 4 ? 1 : 0) | (h->flags & 2 ? 2 : 0) | (h->flags & 1 ? 4 : 0);
    u64 end;
    u64 filled;
    i64 at;
    if (h->type != 1) { continue; }
    /* The first piece takes the place for all of them. */
    at = __silk_rt_syscall(base == 0 ? 0 : (i64)(base + h->address - skip), (i64)(base == 0 ? span : h->fileSize + skip),
      protection, base == 0 ? 2 : 0x12, fd, (i64)(h->offset - skip), SYS_mmap);
    if (at < 0 && at >= -4095) { goto bad; }
    if (base == 0) { base = (u64)at - (h->address - skip); }
    filled = base + h->address + h->fileSize;
    end = base + h->address + h->memorySize;
    if (end > filled) {
      const u64 next = (filled + PAGE - 1) & ~(PAGE - 1);
      /* All of the last page: the dynamic linker takes its first memory from there. */
      memset((void *)filled, 0, next - filled);
      if (end > next) {
        at = __silk_rt_syscall((i64)next, (i64)(end - next), protection, 0x32, -1, 0, SYS_mmap);
        if (at < 0 && at >= -4095) { goto bad; }
      }
    }
  }
  __silk_rt_syscall(fd, 0, 0, 0, 0, 0, SYS_close);
  if (programCount >= sizeof(copy) / sizeof(copy[0])) { goto bad; }
  for (i = 0; i < programCount; i++) {
    copy[i] = program[i];
    if (program[i].type == 6) { copy[i].address = (u64)&copy - programBase; }
  }
  copy[programCount].type = 3;
  copy[programCount].flags = 4;
  copy[programCount].address = (u64)name - programBase;
  copy[programCount].fileSize = sizeof(name);
  copy[programCount].memorySize = sizeof(name);
  copy[programCount].alignment = 1;
  for (; extra[0] != 0; extra += 2) {
    if (extra[0] == 3) { extra[1] = (u64)&copy; }
    if (extra[0] == 5) { extra[1] = programCount + 1; }
    if (extra[0] == 7) { extra[1] = base; }
    if (extra[0] == 9) { extra[1] = (u64)_start; }
  }
  __asm__ volatile("mov %0, %%rsp\n  xor %%edx, %%edx\n  xor %%ebp, %%ebp\n  jmp *%1" : : "r"(stack), "r"(base + file[3])
    : "rdx", "memory");
  __builtin_unreachable();
bad:
  complain("silk: cannot load the dynamic linker\n");
}

/* Apply the relocations. Until then nothing here may use an address in data. */
static int bindNames(u64 base, const u64 *dynamic) {
  const u64 *tables[2] = {NULL, NULL};
  u64 sizes[2] = {0, 0};
  const Symbol *symbols = NULL;
  const char *text = NULL;
  u64 values[512];
  u64 count = 0;
  int i;
  for (; dynamic[0] != 0; dynamic += 2) {
    if (dynamic[0] == 5) { text = (const char *)(base + dynamic[1]); }
    if (dynamic[0] == 6) { symbols = (const Symbol *)(base + dynamic[1]); }
    if (dynamic[0] == 7) { tables[0] = (const u64 *)(base + dynamic[1]); }
    if (dynamic[0] == 8) { sizes[0] = dynamic[1]; }
    if (dynamic[0] == 23) { tables[1] = (const u64 *)(base + dynamic[1]); }
    if (dynamic[0] == 2) { sizes[1] = dynamic[1]; }
    if (dynamic[0] == 36) { return 0; } /* packed relocations */
  }
  /* The table of names needs the first kind for itself. The dynamic linker may apply them again. */
  for (i = 0; i < 2; i++) {
    const u64 *entry = tables[i];
    u64 size = sizes[i];
    for (; size >= 24; size -= 24, entry += 3) {
      if ((u32)entry[1] == 8) { *(u64 *)(base + entry[0]) = base + entry[2]; }
    }
  }
  for (i = 0; i < 2; i++) {
    const u64 *entry = tables[i];
    u64 size = sizes[i];
    for (; size >= 24; size -= 24, entry += 3) {
      const u32 kind = (u32)entry[1];
      const Symbol *symbol = &symbols[entry[1] >> 32];
      u64 value;
      if (kind == 8) { continue; }
      if (kind != 1 && kind != 6 && kind != 7) { return 0; }
      if (symbol->section != 0) {
        value = base + symbol->value;
      } else {
        value = (u64)find(text + symbol->name);
        /* A weak name may have no meaning, and nothing calls the function that starts glibc. */
        if (value == 0 && symbol->info >> 4 != 2 && !startsWith(text + symbol->name, "__libc_start_main")) { return 0; }
      }
      if (count == sizeof(values) / sizeof(values[0])) { return 0; }
      values[count++] = value + (kind == 1 ? entry[2] : 0);
    }
  }
  /* Only once every name is known: the dynamic linker adds to what it finds in the places for calls. */
  count = 0;
  for (i = 0; i < 2; i++) {
    const u64 *entry = tables[i];
    u64 size = sizes[i];
    for (; size >= 24; size -= 24, entry += 3) {
      if ((u32)entry[1] != 8) { *(u64 *)(base + entry[0]) = values[count++]; }
    }
  }
  return 1;
}

/* The kernel starts a program with nothing in this register, and the dynamic linker with a function to
   call at exit. The latter has run if a user named it on the command line, and everything is ready. */
__asm__(".text\n.globl __silk_own_start\n.type __silk_own_start,@function\n__silk_own_start:\n"
  "  test %rdx, %rdx\n  jz own_first\n  jmp _start\n.size __silk_own_start,.-__silk_own_start\n");

/* Every process writes to about this much of its heap and stack, also one that finds everything in its
   cache. The kernel makes pages that it is asked for at once in less than half the time of a fault for
   each. Old kernels refuse, and then the pages come with the faults. */
#define FIRST_HEAP (32ul << 10)
#define FIRST_STACK (32ul << 10)
/* `c/session_image.silk` asks for more of the stack, down to here. */
#define STACK (160ul << 10)

static void makeFirstPages(const i64 *stack) {
  const u64 end = (u64)stack & ~(PAGE - 1);
  /* The kernel makes the stack larger for an access below it, but not for `madvise`. */
  *(volatile u8 *)(end - STACK) = 0;
  __silk_rt_syscall((i64)(end - FIRST_STACK), FIRST_STACK, 23, 0, 0, 0, SYS_madvise);
  if (extend(0)) {
    const u64 start = (u64)top & ~(PAGE - 1);
    filled = start + FIRST_HEAP;
    __silk_rt_syscall((i64)start, FIRST_HEAP, 23, 0, 0, 0, SYS_madvise);
  }
}

/* `own_first`, which is `_start` in `memory.s`, comes here. */
HIDDEN void own_rt_start(i64 *stack) {
  const int argc = (int)stack[0];
  char **argv = (char **)(stack + 1);
  char **envp = argv + argc + 1;
  char **variable = envp;
  u64 *extra;
  u64 *each;
  const Header *headers = NULL;
  const Header *constant = NULL;
  const u64 *dynamic = NULL;
  const u64 *starters = NULL;
  u64 count = 0;
  u64 base = 0;
  u64 image = 0;
  u64 random = 0;
  u64 i;
  const char *name = NULL;
  int isSystem = mayUseLlvm(argv);
  for (; *variable != NULL; variable++) {
    const char *text = *variable;
    if (text[0] == 'L' && (startsWith(text, "LD_PRELOAD=") || startsWith(text, "LD_AUDIT="))) { isSystem = 1; }
    if (text[0] == 'S' && startsWith(text, "SILK_SYSTEM_LIBC=")) { isSystem = 1; }
  }
  if (__silk_rt_syscall((i64)"/etc/ld.so.preload", 4, 0, 0, 0, 0, SYS_access) == 0) { isSystem = 1; }
  extra = (u64 *)(variable + 1);
  for (each = extra; each[0] != 0; each += 2) {
    if (each[0] == 3) { headers = (const Header *)each[1]; }
    if (each[0] == 5) { count = each[1]; }
    if (each[0] == 25) { random = each[1]; }
    if (each[0] == 31) { name = (const char *)each[1]; }
    if (each[0] == 33) { image = each[1]; }
  }
  for (i = 0; i < count; i++) {
    if (headers[i].type == 6) { base = (u64)headers - headers[i].address; }
  }
  for (i = 0; i < count; i++) {
    if (headers[i].type == 2) { dynamic = (const u64 *)(base + headers[i].address); }
    if (headers[i].type == 0x6474e552) { constant = &headers[i]; }
  }
  if (isSystem || dynamic == NULL || !bindNames(base, dynamic)) { useSystemLibc(stack, extra, base, headers, count); }
  for (i = 0; i < count; i++) {
    if (headers[i].type == 7) { locals = &headers[i]; }
  }
  if (constant != NULL) {
    const u64 from = (base + constant->address) & ~(PAGE - 1);
    const u64 to = (base + constant->address + constant->memorySize) & ~(PAGE - 1);
    if (to > from) { __silk_rt_syscall((i64)from, (i64)(to - from), 1, 0, 0, 0, SYS_mprotect); }
  }
  own_stack = stack;
  startedAs = name;
  environ = envp;
  loadedAt = base;
  kernelImage = image;
  guard = random != 0 ? *(const u64 *)random & ~0xfful : 0;
  if (argc > 0) { __silk_rt_program = argv[0]; }
  makeFirstPages(stack);
  {
    static u8 space[4096] __attribute__((aligned(64)));
    const u64 size = localSize();
    u8 *block = space;
    Thread *self;
    if (size + 128 + sizeof(Thread) > sizeof(space)) {
      const i64 at = map(size + 128 + sizeof(Thread));
      if (at < 0 && at >= -4095) { _exit(127); }
      block = (u8 *)at;
    }
    self = (Thread *)(((u64)block + size + 63) & ~63ul);
    setUpThread(self);
    __silk_rt_syscall(0x1002, (i64)self, 0, 0, 0, 0, SYS_arch_prctl);
  }
  for (count = 0; dynamic[0] != 0; dynamic += 2) {
    if (dynamic[0] == 25) { starters = (const u64 *)(base + dynamic[1]); }
    if (dynamic[0] == 27) { count = dynamic[1] / 8; }
  }
  for (i = 0; i < count; i++) {
    /* A placeholder of the linker is 0 or -1. */
    if (starters[i] + 1 > 1) { ((void (*)(int, char **, char **))starters[i])(argc, argv, envp); }
  }
  _exit(main(argc, argv, envp));
  __builtin_unreachable();
}
