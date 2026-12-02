#include <dlfcn.h>
#include <signal.h>
#include <stdint.h>
#include <sys/wait.h>
#include <unistd.h>
#include <unwind.h>
#include <sys/ucontext.h>

#ifndef SILK_UNWIND_CONTROL
extern "C" void silk_personality(void) __asm("___silk_foreign_personality");
extern "C" int silk_native_throw(void);
extern "C" int silk_native_run(int (*entry)(void));
static void *silk_image;
static volatile sig_atomic_t traced_silk_frame;
static int witness_pipe;

static _Unwind_Reason_Code frame(struct _Unwind_Context *context, void *raw) {
  int *stage = (int *)raw;
  Dl_info info = {};
  if (!dladdr((void *)_Unwind_GetIP(context), &info)) return _URC_NO_REASON;
  if (info.dli_saddr == (void *)silk_native_throw) {
    *stage = 1;
  } else if (info.dli_saddr == (void *)silk_native_run) {
    traced_silk_frame = *stage == 2;
    return _URC_END_OF_STACK;
  } else if (*stage == 1 && info.dli_fbase == silk_image) {
    // The only executable frame between these two native calls is the Silk callback body.
    *stage = 2;
  }
  return _URC_NO_REASON;
}

static void trapped(int number, siginfo_t *, void *raw) {
  const ucontext_t *context = (const ucontext_t *)raw;
  const uintptr_t pc = context->uc_mcontext->__ss.__pc;
  char witness = 'P';
  if (number != SIGTRAP) witness = 'S';
  else if (!traced_silk_frame) witness = 'B';
  else if (pc != (uintptr_t)silk_personality) witness = 'A';
  (void)write(witness_pipe, &witness, 1);
  // Darwin need not reset SIGTRAP for SA_RESETHAND. Restore its default action explicitly.
  (void)signal(SIGTRAP, SIG_DFL);
  (void)raise(SIGTRAP);
}
#endif

extern "C" __attribute__((noinline)) int silk_native_throw(void) {
#ifndef SILK_UNWIND_CONTROL
  int stage = 0;
  _Unwind_Backtrace(frame, &stage);
#endif
  throw 42;
}

#ifdef SILK_UNWIND_CONTROL
int main(void) {
  try {
    return silk_native_throw();
  } catch (int value) {
    return value == 42 ? 0 : 1;
  }
}
#else
extern "C" int silk_native_run(int (*entry)(void)) {
  Dl_info image = {};
  if (!dladdr((void *)entry, &image)) return 9;
  silk_image = image.dli_fbase;
  int channel[2];
  if (pipe(channel)) return 1;
  const pid_t child = fork();
  if (child < 0) return 2;
  if (child == 0) {
    close(channel[0]);
    witness_pipe = channel[1];
    struct sigaction action = {};
    action.sa_sigaction = trapped;
    action.sa_flags = SA_SIGINFO | SA_RESETHAND;
    sigemptyset(&action.sa_mask);
    if (sigaction(SIGTRAP, &action, nullptr)) _exit(3);
    try {
      _exit(entry() == 0 ? 4 : 5);
    } catch (...) {
      // Removing Silk's personality lets the exception reach this handler: that must fail.
      _exit(6);
    }
  }
  close(channel[1]);
  int status = 0;
  if (waitpid(child, &status, 0) != child) return 7;
  char witness = 0;
  const ssize_t received = read(channel[0], &witness, 1);
  close(channel[0]);
  if (!WIFSIGNALED(status) || WTERMSIG(status) != SIGTRAP || received != 1) return 8;
  return witness == 'P' ? 0 : witness;
}
#endif
