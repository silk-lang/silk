"""Installed companion to silk. Invoked with Python isolated mode, -I -S."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
if sys.version_info < (3, 11):
    sys.exit("silk requires Python 3.11+ for package tools")
from sources import HOME, REV, key, manifest, read, require, resolve, trust, trusted_package


def remote(exe, args):
    from runner import execute
    parser = argparse.ArgumentParser(prog="silk x", allow_abbrev=False)
    parser.add_argument("source", metavar="github:owner/repo@selector")
    for flag in ("inspect", "locked", "offline", "update"):
        parser.add_argument("--" + flag, action="store_true")
    parser.add_argument("--path", default=".")
    parser.add_argument("--member")
    parser.add_argument("--allow-host", help="also permit this HTTPS Git host")
    parser.add_argument("--lock", help="explicit task lock for CI")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--build", action="store_true", help="request an isolated Silk build with subprocesses")
    mode.add_argument("--native", action="store_true", help="request unrestricted local execution (requires approval)")
    auth = parser.add_mutually_exclusive_group()
    auth.add_argument("--allow-all", action="store_true",
                      help="trust this invocation with unrestricted native access, without prompting")
    auth.add_argument("--policy")
    auth.add_argument("--deny-all", action="store_true")
    # Split before the task so its options cannot modify the supervisor.
    at = 0
    seen = False
    while at < len(args):
        token = args[at]
        if token in ("--path", "--member", "--lock", "--policy", "--allow-host"):
            at += 2
            continue
        if not token.startswith("-"):
            if seen:
                break
            seen = True
        at += 1
    opts = parser.parse_args(args[:at])
    if opts.allow_all:
        require(not (opts.build or opts.inspect or opts.update or os.getenv("CI")),
                "--allow-all is for a single native run outside CI, without --build, --inspect or --update")
        opts.native = True
    opts.task = args[at] if at < len(args) else None
    opts.args = args[at + 1:]
    return execute(exe, opts)


def main(exe, command, args):
    os.umask(0o077)
    require(HOME.is_absolute(), "set an absolute SILK_HOME")
    if command == "resolve":
        root, owner, alias, git, spec, subdir, network, mode, session = args
        fixed = REV.fullmatch(spec)
        lock = HOME / "pins" / key([git, spec, subdir]) if fixed else Path(root) / "silk.lock"
        if session and not fixed:
            import resolution
            result = resolution.select(exe, Path(session), Path(root), owner + "." + alias, git, spec, subdir,
                                       network == "offline", mode == "locked")
            if result is None:
                return 4
            path, entry = result
        else:
            path, entry = resolve(exe, git, spec, subdir, lock, "pin" if fixed else owner + "." + alias,
                                  offline=network == "offline", locked=not fixed and mode == "locked")
        print(trusted_package(Path(root), entry) + str(path), end="")
    elif command == "verify-package":
        from sources import verify_package
        verify_package(Path(args[0]), Path(args[1]), args[2])
    elif command == "commit-lock":
        import resolution
        resolution.commit(Path(args[0]), Path(args[1]))
    elif command == "trust":
        require(len(args) == 1, "usage: silk trust <review digest>")
        trust(args[0])
    elif command == "update":
        require(len(args) == 1, "usage: silk update <dependency>")
        doc = manifest(Path.cwd())
        alias = args[0]
        dep = doc["dependencies"][alias]
        edge = doc["package"]["name"] + "." + alias
        lock = Path.cwd() / "silk.lock"
        previous = read(lock, {}).get("sources", {}).get(edge)
        _, entry = resolve(exe, dep["git"], dep["version"], dep.get("path", "."), lock, edge, update=True)
        print(json.dumps({"before": previous, "after": entry}, indent=2))
    elif command == "x":
        return remote(exe, args)
    elif command == "check":
        import permissions
        return permissions.check(*args)
    elif command == "permissions":
        import permissions
        return permissions.run(exe, args)
    else:
        from runner import local
        return local(exe, command, args)


if __name__ == "__main__":
    try:
        sys.exit(main(Path(sys.argv[1]).resolve(), sys.argv[2], sys.argv[3:]))
    except KeyboardInterrupt:
        sys.exit(130)
    except (ValueError, OSError, KeyError, IndexError, TypeError, AttributeError,
            EOFError, RecursionError, subprocess.SubprocessError) as exc:
        print("silk: " + ascii(str(exc))[1:-1], file=sys.stderr)
        sys.exit(2)
