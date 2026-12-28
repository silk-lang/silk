"""Linux isolation for Silk. No fallback to unsandboxed execution."""
import ctypes as C
import errno
import os
from pathlib import Path
import platform
import resource
import subprocess
import tempfile

from sources import require

BWRAP = "/usr/bin/bwrap"
MIB = 1024 * 1024
# No process creation in the task profile. execve starts the image inside
# the empty mount namespace. A replacement image inherits every restriction.
COMMON = """
read write readv writev pread64 pwrite64 open openat close lseek
fstat stat lstat newfstatat statx statfs fstatfs getdents getdents64
access faccessat faccessat2 readlink readlinkat getcwd chdir fchdir
fcntl dup dup2 dup3 flock ftruncate truncate fsync fdatasync
mkdir mkdirat rename renameat renameat2 rmdir unlink unlinkat
mmap mprotect munmap mremap brk madvise arch_prctl
rt_sigaction rt_sigprocmask rt_sigreturn sigaltstack
set_tid_address set_robust_list rseq futex sched_getaffinity sched_yield
getpid gettid getppid getuid geteuid getgid getegid getgroups
uname sysinfo getrandom gettimeofday clock_gettime clock_getres
clock_nanosleep nanosleep getrlimit prlimit64
poll ppoll wait4 waitid select pselect6 umask execve exit exit_group
"""
BUILD = """
clone clone3 pipe pipe2 socketpair sendmsg recvmsg
kill tgkill setpgid getpgid setsid prctl fchmod chmod fchmodat
link linkat copy_file_range sendfile fallocate
"""


def filter_fd(file, build):
    lib = C.CDLL("libseccomp.so.2")
    lib.seccomp_init.restype = C.c_void_p
    context = C.c_void_p(lib.seccomp_init(0x00050000 | errno.EPERM))
    require(context.value, "seccomp initialization failed")
    try:
        for name in (COMMON + (BUILD if build else "")).split():
            number = lib.seccomp_syscall_resolve_name(name.encode())
            require(number >= 0 and lib.seccomp_rule_add(context, 0x7fff0000, number, 0) == 0,
                    f"cannot install seccomp rule for {name}")
        require(lib.seccomp_export_bpf(context, file.fileno()) == 0, "cannot export sandbox filter")
        file.seek(0)
    finally:
        lib.seccomp_release(context)


def limits():
    for kind, limit in ((resource.RLIMIT_CORE, 0), (resource.RLIMIT_CPU, 45),
                        (resource.RLIMIT_FSIZE, 64 * MIB), (resource.RLIMIT_NOFILE, 256),
                        (resource.RLIMIT_AS, 4 * 1024 * MIB), (resource.RLIMIT_NPROC, 256)):
        _, maximum = resource.getrlimit(kind)
        bound = limit if maximum < 0 else min(limit, maximum)
        resource.setrlimit(kind, (bound, bound))


def clean(raw):
    text = "".join(c if c.isprintable() or c in "\n\t" else "?" for c in raw.decode(errors="replace"))
    if os.getenv("GITHUB_ACTIONS"):
        # Guest output is data, never workflow commands.
        text = text.replace("::", ": :").replace("##[", "# #[")
    return text


def command(argv, mounts, work, *, build=False, env=None, writable=None, output_limit=MIB):
    require(platform.system() == "Linux" and platform.machine() == "x86_64" and Path(BWRAP).is_file(),
            "sandbox unavailable (requires Linux x86-64, bubblewrap and libseccomp)")
    with tempfile.TemporaryFile() as bpf, tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
        filter_fd(bpf, build)
        args = [BWRAP, "--unshare-user", "--unshare-all", "--disable-userns", "--die-with-parent",
                "--new-session", "--cap-drop", "ALL", "--size", str(32 * MIB),
                "--tmpfs", "/tmp", "--dir", "/work", "--dir", "/out", "--dir", "/scratch",
                "--dev", "/dev", "--seccomp", str(bpf.fileno())]
        if build:
            args += ["--proc", "/proc"]
        for name in ("libc.so.6", "libm.so.6", "libpthread.so.0", "libdl.so.2", "libgcc_s.so.1",
                     "librt.so.1", "libz.so.1"):
            lib = Path("/lib/x86_64-linux-gnu") / name
            if lib.exists():
                args += ["--ro-bind", str(lib.resolve()), str(lib)]
        ld = Path("/lib64/ld-linux-x86-64.so.2")
        args += ["--ro-bind", str(ld.resolve()), str(ld)]
        for dest, src in mounts.items():
            args += ["--ro-bind", str(src), dest]
        for dest, src in (writable or {}).items():
            args += ["--bind", str(src), dest]
        # Keep granted variables out of the launcher's environment and argv.
        with tempfile.TemporaryFile() as settings:
            for name, value in {"HOME": "/tmp", "TMPDIR": "/tmp", **(env or {})}.items():
                settings.write(b"--setenv\0" + os.fsencode(name) + b"\0" + os.fsencode(value) + b"\0")
            settings.seek(0)
            args += ["--clearenv", "--args", str(settings.fileno()), "--chdir", work, "--", *argv]
            result = subprocess.run(args, env={}, stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr,
                                    pass_fds=(bpf.fileno(), settings.fileno()), preexec_fn=limits, timeout=60)
        stdout.seek(0)
        stderr.seek(0)
        out, err = stdout.read(output_limit + 1), stderr.read(output_limit + 1)
        require(max(len(out), len(err)) <= output_limit, "sandbox output limit exceeded")
        return result.returncode, clean(out), clean(err)


def compiler_mounts(exe):
    std = (exe.parent.parent / "lib/silk/stdlib").resolve()
    require((std / "build/mod.silk").is_file(), "install the matching standard library beside the compiler")
    return {"/bin/silk": exe, "/stdlib": std}
