# Pollable process signals

Use `std.os.signal_watch.SignalWatch` on Linux or macOS to receive signals
from a file descriptor. Create the watch and register signals on the main
thread before starting worker threads. Stop the senders and join the workers
before removing signals or closing the watch.

## Isolated delivery check

Run this example as a **separate process**. It sends itself `SIGUSR1`,
which normally terminates a process. The regular test suite only opens empty
descriptors and checks invalid or absent registrations.

```vel
import std.os.signal_watch { SignalWatch, SignalError, SIGUSR1 }
import std.os.env { getpid }
import std.os.proc { kill }
import std.os.thread { PollFd, poll, POLLIN }

fn check() -> Result<i32, SignalError> {
  w := try SignalWatch.open();
  _ := try w.add(SIGUSR1);
  p: PollFd = { w.descriptor(), POLLIN, 0 };
  if (unsafe { kill(getpid(), SIGUSR1) } != 0) return .Ok(1);
  if (unsafe { poll(&mut p, 1, 1000) } != 1) return .Ok(2);
  events: [4]i32 = {};
  count := try w.read(events[..]);
  if (count != 1 || events[0] != SIGUSR1) return .Ok(3);
  remaining := try w.read(events[..]);
  if (remaining != 0) return .Ok(4);
  _ := try w.remove(SIGUSR1);
  _ := try w.close();
  return .Ok(0);
}

fn main() -> i32 {
  return match check() {
    .Ok(value) => value,
    .Err(err) => err.code,
  };
}
```

## Ownership

- `open()` creates a close-on-exec descriptor. `descriptor()` borrows
  it for polling. Let the watch manage descriptor reads and closure.
- `add(number)` and `remove(number)` return whether the registration changed.
  `contains(number)` reports current membership. Each signal has one owner
  among watches in the process. A competing registration returns `EBUSY`.
  Coordinate other libraries' use of signal handlers and thread masks separately.
- `read(out)` returns the number of entries written, up to 16 per call. An
  empty output preserves all pending events. Drain until zero for edge-triggered
  polling. Standard signals can coalesce. Linux real-time signals can repeat.
- Keep the watch on its creating thread. Use `close()` to check restoration
  errors. Drop attempts to restore each remaining registration and closes the
  descriptor. `SignalError` carries the operation and native error number.

## Operating system behavior

**Linux** uses a nonblocking `signalfd`. Adding a signal blocks it on the
calling thread. Threads created later inherit this mask, including when a
child runs another executable. Other existing threads can still receive
the signal directly. Removal preserves prior blocks. For signals blocked
by this watch, removal drains pending instances before unblocking. An arrival
during teardown can still trigger the original action. Keep signals sent to
individual threads on the thread that owns the watch.

**macOS** uses `kqueue` with `EVFILT_SIGNAL` and a zero timeout for reads.
For signals with terminating or stopping defaults, registration installs
`SIG_IGN` process-wide and saves the previous action. An executed child
inherits ignored signals unless the launcher resets them. The actions for
`SIGURG`, `SIGCONT`, `SIGCHLD`, `SIGWINCH` and `SIGINFO` stay intact.

Both implementations reject `SIGKILL`, `SIGSTOP` and the synchronous fault
signals `SIGILL`, `SIGFPE`, `SIGSEGV` and `SIGBUS`. Linux also reserves 32
and 33 for libc. Use asynchronous process signals with these watches.

Live delivery, prior-mask restoration, drop, competing registrations and
queued real-time signals were exercised in isolated Linux x86-64 processes.
The macOS arm64 implementation was cross-compiled to object files only.
Direct cross-linking currently encounters the missing `_madvise` import
from `std.os.mem`. Darwin runtime behavior still needs host verification.

Adapted from [Silk's signal watch](https://github.com/silk-lang/silk/blob/2a50c925b/stdlib/silk/system/signal_watch.silk)
under the [Silk license](../LICENSE-silk).
