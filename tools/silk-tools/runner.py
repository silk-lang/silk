"""Caller-owned decisions for isolated task hosts."""
import contextlib
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import tomllib

import permissions
import sandbox
from sources import HOME, NAME, REV, atomic, canonical, choose, fingerprint, key, manifest, read, relative, require, resolve, serial

PROFILE = 2
SENSITIVE = {".git", ".ssh", ".aws", ".config", ".silk-cache", ".silk", ".gnupg", ".npmrc",
             ".netrc", "silk.lock", "silk.toml", "silk.work.toml"}
NOFOLLOW = os.O_NOFOLLOW | os.O_CLOEXEC
DIRECTORY = NOFOLLOW | os.O_RDONLY | os.O_DIRECTORY


def resources(data):
    require(isinstance(data, dict) and not set(data) - {"read", "create", "env", "about"},
            "unsupported permissions (only read, create and env are available)")
    result = {}
    for kind in ("read", "create", "env"):
        names = data.get(kind, [])
        require(isinstance(names, list) and all(isinstance(x, str) for x in names), "expected a list of names")
        for name in names:
            if kind == "env":
                require(re.fullmatch("[A-Za-z_][A-Za-z0-9_]*", name) and not name.startswith(
                    ("LD_", "DYLD_", "GCONV_", "PYTHON", "GLIBC_", "MALLOC_", "SILK_", "BWRAP_"))
                    and name not in ("PATH", "HOME", "TMPDIR", "LOCPATH", "TZDIR"), "reserved environment name")
            else:
                relative(name.removesuffix("/"))
                require(not any(p in SENSITIVE or p.startswith(".env") for p in Path(name).parts),
                        "sensitive path requested")
        result[kind] = sorted(set(names))
    require(len(result["create"]) <= 1, "only one create directory supported")
    return result


def review(options, subject, requests):
    stamp = key(subject)
    file = HOME / "approvals" / stamp
    history = HOME / "reviews" / key([subject[field] for field in ("origin", "path", "task", "caller")])
    previous = read(history)
    if previous and subject["rev"] != previous["rev"]:
        print("Previous revision " + previous["rev"], file=sys.stderr)
        delta = {k: {"added": sorted(set(v) - set(previous["requests"][k])),
                     "removed": sorted(set(previous["requests"][k]) - set(v))} for k, v in requests.items()}
        print("Request changes " + json.dumps(delta), file=sys.stderr)
    print(f'{subject["origin"]}@{subject["rev"]}  {subject["path"]}  task {subject["task"]}', file=sys.stderr)
    print("Isolated Linux task. All native code shares these grants. Native behavior unknown.", file=sys.stderr)
    print(f"Subject {stamp}", file=sys.stderr)
    print("Whole task host may use " + json.dumps(subject["inferred"]), file=sys.stderr)
    print("Author requests " + json.dumps(requests), file=sys.stderr)
    if options.deny_all:
        grants = resources({})
    elif options.policy:
        policy = tomllib.loads(Path(options.policy).read_text())
        require(policy.get("subject") == stamp, f"policy must pin subject {stamp}")
        grants = resources(policy["allow"])
    else:
        saved = read(file) if not os.getenv("CI") else None
        if saved and saved.get("subject") == subject:
            grants = resources(saved["allow"])
        else:
            require(sys.stdin.isatty() and sys.stderr.isatty() and not os.getenv("CI"),
                    f"approval required for subject {stamp}, use --deny-all or --policy")
            print("Read paths under /work. New files under /out. Values can appear in task output.", file=sys.stderr)
            response = input("Allow [o]nce, [r]emember, [e]dit or [d]eny? ").strip()
            require(response in ("o", "r", "e"), "execution declined")
            grants = requests
            if response == "e":
                grants = {kind: [v for v in items if input(f"Allow {kind} {v!r}? [y/N] ") == "y"]
                          for kind, items in requests.items()}
            if response == "r":
                atomic(file, {"subject": subject, "allow": grants})
    for kind in grants:
        require(set(grants[kind]) <= set(requests[kind]), "policy exceeds declared scope")
    atomic(history, {"rev": subject["rev"], "requests": requests})
    return grants


@contextlib.contextmanager
def directory(root, path, create=False):
    fd = os.open(root, DIRECTORY)
    try:
        for name in path.parts:
            relative(name)
            if create:
                try:
                    os.mkdir(name, mode=0o700, dir_fd=fd)
                except FileExistsError:
                    pass
            child = os.open(name, DIRECTORY, dir_fd=fd)
            os.close(fd)
            fd = child
        yield fd
    finally:
        os.close(fd)


def copy_input(parent, name, dest, budget, manifest=False):
    require(manifest or (name not in SENSITIVE and not name.startswith(".env")), "sensitive input in selection")
    fd = os.open(name, NOFOLLOW | os.O_NONBLOCK | os.O_RDONLY, dir_fd=parent)
    try:
        info = os.fstat(fd)
        budget[0] -= 1
        require(budget[0] >= 0, "too many inputs")
        if not manifest and stat.S_ISDIR(info.st_mode):
            dest.mkdir()
            for item in os.listdir(fd):
                copy_input(fd, relative(item), dest / item, budget)
        else:
            require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1, "expected a regular input")
            budget[1] -= info.st_size
            require(budget[1] >= 0, "input size limit exceeded")
            with os.fdopen(fd, "rb", closefd=False) as stream, dest.open("xb") as out:
                data = stream.read(info.st_size + 1)
                require(len(data) == info.st_size, "input changed")
                out.write(data)
    finally:
        os.close(fd)


def publish(root, stage, dest):
    # Guest has exited and the PID namespace is dead. Validate every file
    # before creating any name in the caller's directory.
    fingerprint(stage)
    files = []
    for path in stage.rglob("*"):
        if path.is_file():
            name = relative(str(path.relative_to(stage)))
            require(not any(p.startswith(".") or p in SENSITIVE for p in Path(name).parts),
                    "invalid output path")
            files.append((path, Path(dest) / name))
    for src, target in files:
        with directory(root, target.parent, True) as parent:
            fd = os.open(target.name, NOFOLLOW | os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600, dir_fd=parent)
            with os.fdopen(fd, "wb") as output, src.open("rb") as stream:
                shutil.copyfileobj(stream, output)


def compile_task(exe, project, identity, tmp):
    deps = sandbox.compiler_mounts(exe)
    # Only a verified toolchain and immutable, caller-data-free inputs enter
    # this cache. Execute a private copy, never the shared path.
    digest = key([PROFILE, identity, Path(permissions.__file__).read_text(), hashlib.sha256(exe.read_bytes()).hexdigest(),
                  fingerprint(deps["/stdlib"])])
    store = HOME / "task-hosts" / digest
    binary = tmp / "host"
    with serial(store / "lock"):
        cached = store / "host"
        receipt = store / "digest"
        if cached.exists() and receipt.exists():
            data = cached.read_bytes()
            evidence = read(receipt)
            require(evidence["digest"] == hashlib.sha256(data).hexdigest(), "cached task executable changed")
            inferred = evidence["inferred"]
        else:
            work = tmp / "compile"
            work.mkdir()
            code, out, err = sandbox.command(
                ["/bin/silk", "--stdlib", "/stdlib", "--root", "/project", "--no-cache", "-j", "1",
                 "--dump=task-host", "--backend=direct", "-O0", "-o", "/scratch/task", "tasks.silk"],
                {**deps, "/project": project}, "/project", build=True, writable={"/scratch": work}, output_limit=8 * sandbox.MIB)
            require(not code, "isolated compilation failed\n" + err + out)
            raw = err.partition("\n--- silk permissions ---\n")[2]
            raw, end, _ = raw.partition("--- end permissions ---\n")
            require(end, "missing task host evidence")
            inferred = permissions.task_host(raw)
            task = work / "task"
            require(stat.S_ISREG(task.lstat().st_mode) and task.stat().st_nlink == 1, "invalid task executable")
            data = task.read_bytes()
            atomic(cached, data, binary=True)
            atomic(receipt, {"digest": hashlib.sha256(data).hexdigest(), "inferred": inferred})
        binary.write_bytes(data)
        binary.chmod(0o500)
    return binary, hashlib.sha256(data).hexdigest(), inferred, digest


def run_task(exe, project, subject, grants, args, tmp, binary):
    inputs, output, protocol = (tmp / s for s in ("inputs", "output", "protocol"))
    for folder in (inputs, output, protocol):
        folder.mkdir()
    budget = [10000, 64 * sandbox.MIB]
    for name in grants["read"]:
        path = Path(name)
        target = inputs / path
        target.parent.mkdir(parents=True, exist_ok=True)
        with directory(Path.cwd(), path.parent) as parent:
            copy_input(parent, path.name, target, budget)
    variables = {v: os.environ[v] for v in grants["env"] if v in os.environ}
    variables.update(SILK_PROJECT_ROOT="/project", SILK_CACHE_DIR="/tmp",
                     SILK_BUILD_REQUEST_OUT="/scratch/intent.json")
    writable = {"/scratch": protocol}
    if grants["create"]:
        writable["/out"] = output
    code, out, err = sandbox.command(
        ["/bin/task", "task", subject["task"], *args],
        {"/bin/task": binary, "/project": project, "/work": inputs}, "/project",
        writable=writable, env=variables)
    require(not os.path.lexists(protocol / "intent.json"), "remote tasks cannot submit a build")
    if not code and grants["create"]:
        fingerprint(output)
        print("Proposed new files " + json.dumps(sorted(str(p.relative_to(output))
                                                      for p in output.rglob("*") if p.is_file())), file=sys.stderr)
        if sys.stdin.isatty() and not os.getenv("CI"):
            require(input("Copy new files? [y/N] ") == "y", "outputs discarded")
        publish(Path.cwd(), output, grants["create"][0])
    sys.stdout.write(out)
    sys.stderr.write(err)
    return code


def execute(exe, options):
    if options.source.startswith("dep:"):
        # Run a dependency as an independent guest with its own task host.
        # Never mount the parent project or inherit its package permissions.
        alias = options.source[4:]
        doc = manifest(Path.cwd())
        dep = doc["dependencies"][alias]
        require(not options.update and not options.lock and options.path == ".", "use silk update for dependencies")
        options.path = dep.get("path", ".")
        options.source = dep["git"] + "@" + dep.get("rev", dep.get("version", ""))
        if "version" in dep:
            options.locked = True
            options.lock = "silk.lock"
            edge = doc["package"]["name"] + "." + alias
        else:
            edge = "task"
    else:
        edge = "task"
    source, sep, spec = options.source.rpartition("@")
    require(sep and spec, "specify a full commit or version")
    url = canonical(source)
    require(url.startswith("https://github.com/") or
            (options.allow_host and url.startswith("https://" + options.allow_host + "/")),
            "expected github:owner/repo@version or an explicitly allowed HTTPS Git host")
    if os.getenv("CI") and not options.inspect:
        require(REV.fullmatch(spec) or (options.locked and options.lock), "CI requires a commit or --locked --lock FILE")
        require(options.deny_all or options.policy, "CI requires --deny-all or --policy")
    subdir = relative(options.path, root=True)
    lock = HOME / "task-locks" / (key([url, spec, subdir]) + ".json")
    if options.lock:
        lock = Path(options.lock)
    if options.update:
        require(not options.inspect and not options.locked, "--update requires an unlocked execution")
    before = read(lock)
    root, info = resolve(exe, url, spec, subdir, lock, edge, offline=options.offline,
                         locked=options.locked, update=options.update, preview=options.update)
    if options.member:
        workspace = tomllib.loads((root / subdir / "silk.work.toml").read_text())
        member = relative(workspace["members"][options.member])
        require(not workspace.get("needs", {}).get(f"{options.member}:task:{options.task}"),
                "remote workspace prerequisites need separate approval")
        subdir = str(Path(subdir) / member)
    project = root / subdir
    doc = manifest(project)
    tasks = doc.get("tasks", {})
    if options.inspect:
        print(json.dumps({"source": info, "path": subdir, "declared": tasks,
                          "coverage": "author declarations only"}, indent=2))
        return 0
    require(options.task and NAME.fullmatch(options.task), "expected a named task")
    require(not options.task.startswith("-"), "task name cannot be a runner flag")
    require((project / "tasks.silk").is_file(), "no tasks.silk at requested path")
    compiler = json.loads(subprocess.check_output([exe, "--version", "--json"]))
    if "silk" in doc.get("package", {}):
        choose(exe, doc["package"]["silk"], [compiler["version"]])
    requested = resources(tasks.get(options.task, {}))
    args = options.args
    if args[:1] == ["--"]:
        args = args[1:]
    with tempfile.TemporaryDirectory() as folder:
        tmp = Path(folder)
        binary, digest, inferred, build = compile_task(exe, project, [info, subdir], tmp)
        profile = key([PROFILE, Path(__file__).read_text(), Path(sandbox.__file__).read_text()])
        subject = dict(info, path=subdir, profile=profile, task=options.task,
                       compiler=compiler, build=build, inferred=inferred, binary=digest, caller=str(Path.cwd()), argv=key(args))
        grants = review(options, subject, requested)
        if options.update:
            with serial(HOME / "locks" / key(str(lock.absolute()))):
                require(read(lock) == before, "task lock changed during review")
                doc = before or {"schema": 1, "sources": {}}
                doc["sources"][edge] = info
                atomic(lock, doc)
        print("Granted " + json.dumps(grants), file=sys.stderr)
        return run_task(exe, project, subject, grants, args, tmp, binary)


def local(exe, command, args):
    """Run a project from a disposable copy, with no host build cache."""
    require(command in ("build", "run", "task", "test", "plan") and args[:1] == ["--sandbox"],
            "expected --sandbox immediately after build, run, task, test or plan")
    with tempfile.TemporaryDirectory() as temp:
        project = Path(temp) / "project"
        project.mkdir()
        budget = [10000, 64 * sandbox.MIB]
        root = Path.cwd()
        for base, dirs, files in os.walk(root):
            dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("build", "node_modules")]
            rel = Path(base).relative_to(root)
            for name in files:
                if name.startswith(".") or not (name.endswith(".silk") or name in ("silk.toml", "silk.work.toml")):
                    continue
                dest = project / rel / name
                dest.parent.mkdir(parents=True, exist_ok=True)
                with directory(root, rel) as fd:
                    # Only source and manifests enter the project mount.
                    if name.endswith(".toml"):
                        require((Path(base) / name).lstat().st_size <= sandbox.MIB, "manifest too large")
                    copy_input(fd, name, dest, budget, manifest=True)
        print("Isolated project copy. Build products and changes will be discarded.", file=sys.stderr)
        code, out, err = sandbox.command(
            ["/bin/silk", command, "--stdlib", "/stdlib", "-j", "1", "--offline", *args[1:]],
            sandbox.compiler_mounts(exe), "/project", build=True, writable={"/project": project})
        sys.stdout.write(out)
        sys.stderr.write(err)
        return code
